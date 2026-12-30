// SPDX-License-Identifier: GPL-2.0
// Private, diskless t461 guest only. No mapping, device discovery by
// clients, public transport numbers or persistent installation.
#include <linux/anon_inodes.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/pid.h>
#include <linux/poll.h>
#include <linux/sched/signal.h>
#include <linux/uaccess.h>
#include <linux/wait.h>

#define CAP 65536
#define SLOTS 2
#define ATTEMPTS 6

/* Private test calls. The control descriptor stays with the trusted owner.
 * Each writer refers to exactly one lane until its last file release. */
enum { CREATE = 0xe101, BIND, ARM, TAKE, STATUS, REVOKE, RESUME, RETIRE, SUBMIT, STATS };
struct request {
	u64 index, epoch, frame, offset, size;
};
struct span {
	u64 addr, size;
};
enum state { FREE, NEW, IDLE, EMPTY, COPYING, READY, READING, CANCELLING, CLOSED };

struct lane {
	spinlock_t lock;
	wait_queue_head_t barrier;
	struct pid *peer, *caller;
	enum state state;
	bool hold, released, leased, single;
	u8 remaining;
	bool holding, observed;
	struct {
		u8 ready, seen_ready, holds, seen_holds;
	} stats;
	u64 epoch, frame, offset, left;
	size_t first, end;
	u8 data[CAP];
};

static struct lane lanes[SLOTS];
static DEFINE_MUTEX(owner_lock);
static DECLARE_WAIT_QUEUE_HEAD(owner_wait);
static unsigned int created;
static atomic_t opened = ATOMIC_INIT(0);

/* One trusted poller for both lanes. Count a transition only on its
 * first matching poll, even if TAKE leaves a tail or skips polling. */
static __poll_t owner_poll(struct file *file, poll_table *wait)
{
	__poll_t mask = 0, requested = poll_requested_events(wait);
	unsigned int i;

	poll_wait(file, &owner_wait, wait);
	for (i = 0; i < SLOTS; i++) {
		struct lane *p = &lanes[i];

		spin_lock(&p->lock);
		if (p->single && p->state == READY) {
			mask |= EPOLLIN;
			if (!p->observed && (requested & EPOLLIN)) {
				p->observed = true;
				p->stats.seen_ready++;
			}
		} else if (p->single && p->state == COPYING && p->holding) {
			mask |= EPOLLPRI;
			if (!p->observed && (requested & EPOLLPRI)) {
				p->observed = true;
				p->stats.seen_holds++;
			}
		}
		spin_unlock(&p->lock);
	}
	return mask;
}

/* Announce only a validated hold. RESUME can precede the actual wait. */
static bool wait_for_resume(struct lane *p)
{
	bool notify;

	spin_lock(&p->lock);
	notify = p->single && p->state == COPYING;
	if (notify) {
		p->holding = true;
		p->observed = false;
		p->stats.holds++;
	}
	spin_unlock(&p->lock);
	if (notify)
		wake_up_interruptible_poll(&owner_wait, EPOLLPRI);
	return wait_event_timeout(p->barrier, !READ_ONCE(p->hold), 10 * HZ);
}

static long submit(struct file *file, unsigned int op, unsigned long arg)
{
	struct lane *p = file->private_data;
	struct request r;
	size_t n;
	bool hold, notify = false;
	long rc;

	if (op != SUBMIT)
		return -ENOTTY;
	spin_lock(&p->lock);
	if (p->peer != task_tgid(current) ||
	    (p->caller && p->caller != task_pid(current))) {
		spin_unlock(&p->lock);
		return -EPERM;
	}
	/* A single-task binding burns one permit per claim, even on
	 * malformed input. Refusing a syscall is still work. */
	if (p->single && !p->remaining && p->state < CANCELLING) {
		spin_unlock(&p->lock);
		return -EDQUOT;
	}
	if (p->state != EMPTY) {
		rc = p->state >= CANCELLING ? -ECANCELED : -EAGAIN;
		spin_unlock(&p->lock);
		return rc;
	}
	if (p->single) {
		if (!p->caller)
			p->caller = get_pid(task_pid(current));
		--p->remaining;
	}
	p->state = COPYING;
	n = min_t(u64, p->left, CAP);
	/* The single-task interruption test first delivers a full prefix.
	 * The earlier two-task control still pauses on its first copy. */
	hold = p->hold && (!p->single || p->offset == CAP);
	spin_unlock(&p->lock);

	/* No peer access, wait or large copy under a lock. No new arm or
	 * reuse can change identity or extent while this claim exists. */
	if (copy_from_user_nofault(&r, (void __user *)arg, sizeof(r))) {
		rc = -EFAULT;
	} else if (r.index != p - lanes || r.epoch != p->epoch ||
		   r.frame != p->frame || r.offset != p->offset || r.size != n) {
		rc = -EINVAL;
	} else if (hold && !wait_for_resume(p)) {
		rc = -ETIMEDOUT;
	} else if (copy_from_user_nofault(p->data, (void __user *)(arg + sizeof(r)), n)) {
		rc = -EFAULT;
	} else {
		rc = 0;
	}
	spin_lock(&p->lock);
	p->holding = false;
	if (p->state == CANCELLING) {
		p->state = CLOSED;
		rc = -ECANCELED;
	} else if (rc == -EINVAL) {
		p->state = EMPTY;
	} else if (rc) {
		p->state = CLOSED;
	} else {
		p->first = 0;
		p->end = n;
		p->state = READY;
		if (p->single) {
			p->observed = false;
			p->stats.ready++;
			notify = true;
		}
	}
	spin_unlock(&p->lock);
	if (notify)
		wake_up_interruptible_poll(&owner_wait, EPOLLIN);
	return rc;
}

static int writer_gone(struct inode *inode, struct file *file)
{
	struct lane *p = file->private_data;

	spin_lock(&p->lock);
	p->released = true;
	spin_unlock(&p->lock);
	return 0;
}

static const struct file_operations writer_ops = {
	.owner = THIS_MODULE,
	.unlocked_ioctl = submit,
	.release = writer_gone,
};

/* Only this owner can retire or revoke. A stalled submitter owns no
 * lock that this copy needs. Consume at most one slot, keeping any tail. */
static long take(struct lane *p, void __user *arg, const struct request *r)
{
	struct span spans[16];
	size_t left, used = 0;
	u64 count = r->size;
	long rc;
	unsigned int i;

	if (count == 0 || count > ARRAY_SIZE(spans))
		return -EINVAL;
	spin_lock(&p->lock);
	if (p->state != READY) {
		rc = p->state >= CANCELLING ? -ECANCELED : -EAGAIN;
		spin_unlock(&p->lock);
		return rc;
	}
	if (p->frame != r->frame || p->offset != r->offset) {
		spin_unlock(&p->lock);
		return -ESTALE;
	}
	p->state = READING;
	left = p->end - p->first;
	spin_unlock(&p->lock);
	if (copy_from_user_nofault(spans, arg, count * sizeof(*spans)))
		goto fault;
	for (i = 0; i < count && used < left; ++i) {
		size_t n = min_t(u64, spans[i].size, left - used);

		if (copy_to_user_nofault(u64_to_user_ptr(spans[i].addr),
				 p->data + p->first + used, n))
			goto fault;
		used += n;
	}
	spin_lock(&p->lock);
	if (!used) {
		p->state = READY;
		spin_unlock(&p->lock);
		return -EINVAL;
	}
	p->first += used;
	p->offset += used;
	p->left -= used;
	p->state = p->first < p->end ? READY : p->left ? EMPTY : IDLE;
	spin_unlock(&p->lock);
	return used;
fault:
	spin_lock(&p->lock);
	p->state = CLOSED;
	spin_unlock(&p->lock);
	return -EFAULT;
}

static long control(struct file *file, unsigned int op, unsigned long arg)
{
	struct request r;
	struct lane *p;
	struct pid *peer = NULL, *caller = NULL;
	long rc = -EINVAL;

	if (copy_from_user_nofault(&r, (void __user *)arg, sizeof(r)))
		return -EFAULT;
	if (r.index >= SLOTS || !r.epoch)
		return -EINVAL;
	p = &lanes[r.index];
	if (!mutex_trylock(&owner_lock))
		return -EBUSY;
	if (op == CREATE) {
		if (created >= ATTEMPTS || p->leased || r.epoch <= p->epoch)
			goto out;
		++created;
		spin_lock(&p->lock);
		p->single = false;
		p->holding = false;
		p->observed = false;
		memset(&p->stats, 0, sizeof(p->stats));
		p->state = NEW;
		p->epoch = r.epoch;
		p->frame = 0;
		p->released = false;
		p->hold = false;
		spin_unlock(&p->lock);
		rc = anon_inode_getfd("[t461-copy]", &writer_ops, p, O_WRONLY | O_CLOEXEC);
		spin_lock(&p->lock);
		p->leased = rc >= 0;
		spin_unlock(&p->lock);
		goto out;
	}
	if (!p->leased || p->epoch != r.epoch)
		goto out;
	if (op == TAKE) {
		rc = take(p, (void __user *)(arg + sizeof(r)), &r);
		goto out;
	}
	if (op == BIND && r.size > 1 && r.size <= INT_MAX)
		peer = find_get_pid((int)r.size);

	spin_lock(&p->lock);
	switch (op) {
	case BIND:
		/* BIND uses frame as the lifetime claim limit. Zero selects
		 * the original two-thread cancellation control. */
		if (p->state != NEW || !peer || p->released || r.frame > 122)
			break;
		p->single = r.frame != 0;
		p->remaining = r.frame;
		p->peer = peer;
		peer = NULL;
		p->state = IDLE;
		rc = 0;
		break;
	case ARM:
		if (p->state != IDLE || p->released || r.frame <= p->frame ||
		    r.size <= 16 || r.size > 4 * 1024 * 1024 + 16 || r.offset > 1)
			break;
		p->frame = r.frame;
		p->left = r.size;
		p->offset = 0;
		p->hold = r.offset;
		p->state = EMPTY;
		rc = 0;
		break;
	case STATS:
		if (p->single)
			rc = p->stats.ready | (p->stats.seen_ready << 8) |
			     (p->stats.holds << 16) | (p->stats.seen_holds << 24);
		break;
	case STATUS:
		rc = p->state | (p->released ? 256 : 0);
		break;
	case REVOKE:
		if (p->state == COPYING)
			p->state = CANCELLING;
		else if (p->state != CANCELLING)
			p->state = CLOSED;
		rc = 0;
		break;
	case RESUME:
		if (p->state != CANCELLING || !p->hold)
			break;
		WRITE_ONCE(p->hold, false);
		rc = 0;
		break;
	case RETIRE:
		rc = -EAGAIN;
		if (p->state == CLOSED && p->released) {
			peer = p->peer;
			p->peer = NULL;
			caller = p->caller;
			p->caller = NULL;
			p->state = FREE;
			p->leased = false;
			rc = 0;
		}
		break;
	}
	spin_unlock(&p->lock);
	if (op == RESUME && !rc)
		wake_up(&p->barrier);
	put_pid(peer);
	put_pid(caller);
out:
	mutex_unlock(&owner_lock);
	return rc;
}

static int owner_open(struct inode *inode, struct file *file)
{
	if (!is_global_init(current) || atomic_xchg(&opened, 1))
		return -EPERM;
	return 0;
}

static const struct file_operations owner_ops = {
	.owner = THIS_MODULE,
	.open = owner_open,
	.poll = owner_poll,
	.unlocked_ioctl = control,
};

static struct miscdevice device = {
	.minor = MISC_DYNAMIC_MINOR,
	.name = "t461-copy",
	.fops = &owner_ops,
	.mode = 0600,
};

static int __init lab_init(void)
{
	unsigned int i;

	static_assert(STATS == 0xe10a);
	static_assert(sizeof(struct lane) == CAP + 112);
	if (!is_global_init(current))
		return -EPERM;
	for (i = 0; i < SLOTS; ++i) {
		spin_lock_init(&lanes[i].lock);
		init_waitqueue_head(&lanes[i].barrier);
	}
	pr_info("t461 pool=%zu lane=%zu capacity=%d attempts=%d\n",
		sizeof(lanes), sizeof(lanes[0]), CAP, ATTEMPTS);
	return misc_register(&device);
}

module_init(lab_init);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Disposable t461 guest copy fixture");
