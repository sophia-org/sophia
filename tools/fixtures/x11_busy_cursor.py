# Busy-cursor probe for `sophia x-authority-busy-cursor-smoke`.
#
# Sets GTK3's "wait" cursor on a realized window that is never mapped, so the
# probe ends on its own rather than at the harness's first transaction.
# libXcursor builds the cursor with RENDER CreateAnimCursor when the theme's
# watch has several frames.
import gi
gi.require_version('Gtk', '3.0')
gi.require_version('Gdk', '3.0')
from gi.repository import Gdk, Gtk

window = Gtk.Window(title='busy-cursor-probe')
window.realize()
display = Gdk.Display.get_default()
window.get_window().set_cursor(Gdk.Cursor.new_from_name(display, 'wait'))
display.sync()
print('busy-cursor-probe: cursor set', flush=True)
