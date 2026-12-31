---
id: ka7wq3xd
date: 2026-12-31
kind: investigation
status: closed
tags: [investigation, input, security, session]
---
# What an agent lacks to use the whole desktop as a person does

## Question

Super+F12 in the desktop profile switches
[access by key chord](../../sophia-operator-security.md#access-by-key-chord) on, with
`reach="desktop"`. Can the agent then do what a person at the desktop can?

niltempus had assumed so, and stated the intent on 2026-12-31: something akin to
[Skydive](https://openai.com/index/meet-skydive/), and a strong tool for developing
Sophia itself. This note lists what is missing. It is a list to return to. It
approves no work and changes no rule.

## Evidence

Source and documents read at 18a797f3f, a login on Crunch with access on, the
Skydive announcement of 2026-12-14, updated 2026-12-18, and an answer from the
lead agent on the public tree.

In that login `capture` gave a picture and `windows` gave an empty list. The open
windows were X windows, and the profile has no `passphrase` entry.

## Finding and resolution

| Ability | State | Where it belongs |
| --- | --- | --- |
| See the screen | One picture for each request. Skydive describes live video | No task |
| Native windows | Left click, and one key pressed and released | t497, done |
| Browser and X terminals | Built, and off without the `passphrase` entry. Tested with stand-ins, never with the real gpg-agent and pinentry | t497 F5, F3 |
| X menus, popups, scrolling, drags | Not built | t497 F4 |
| Pointer motion, other buttons | The [driver files](../../sophia-driver-files.md) carry both, `sophia agent` offers neither | t497 F4 |
| Whole text, and shortcuts with held modifiers | Not offered by `sophia agent` | [t545](../plans/queue-13-authority-and-lifecycle-hardening.md#t545), deferred |
| Bar, launcher and popouts | Refused. The security document says that the shell gets no input from an agent | [t546](../plans/queue-13-authority-and-lifecycle-hardening.md#t546), deferred pending a decision |
| Ask before a sensitive action | Skydive pauses for a review. Sophia has no such step, only the agent's own instructions | No task |
| The person takes over | Works: their input pauses the agent | t497, done |

### Order recommended with the lead agent

1. Finish F5 and F3. Try the real gpg-agent and a graphical pinentry with a
   throwaway key in a guest: the prompt goes through `sophia passphrase`, the
   agent can neither type into it nor capture it, and cancelling, the lock and SSH
   keys still behave. Crunch uses `pinentry-curses` today, a prompt in a terminal,
   which no mark can keep from an agent. The profile cannot prove which pinentry
   gpg-agent starts.
2. F4 as one pointer operation that Session routes, tied to a fresh view of one
   output and local coordinates. Session checks the topmost target at delivery. A
   protected or changed target is refused, and the input never falls through to
   what is below. Held buttons are released on every interruption.
3. Text and shortcuts, with a scope written down first.
4. Shell reach, under a value of its own that is off by default.

Input stays marked as synthetic in every step. The person's priority, the quiet
time, the time limit and the ways to end access stay as they are.

### Decisions left to niltempus

- May an agent click the bar, launcher and popouts? This changes a public rule.
  The lock, the greeter, prompts, access controls and content marked
  `agent-access="never"` stay out, also when a shell click would act on them indirectly.
- Should the `passphrase` entry go into the daily profile once step 1 has passed?
- Is a review step before sensitive actions wanted from Sophia, or from the agent?

### Rows for the ledger

Steps 1 and 2 stay with t497. The owner requested follow-up tasks for
steps 3 and 4. Both are deferred. Neither changes the access granted
by the current profile.

## Validation and remaining work

No input was sent and no code changed. The gpg-agent, F3 and F4 statements come from
the plan and the documents, not from new tests. Whether single pictures are fast
enough for an agent was not measured.

## Connections

- [t497](../plans/queue-13-authority-and-lifecycle-hardening.md#t497): the design and its parts.
- [What an agent's input does](../../scripting.md#an-agents-input): the requests of today.
- [The whole desktop](../../sophia-operator-security.md#the-whole-desktop): the guarantees and limits.
- [What a ported desktop environment still lacks](dq7fgap3-what-a-ported-desktop-environment-still-lacks-on-sophia.md):
  the other list of this day.
