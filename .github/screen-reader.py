"""Reads a window as a screen reader does, through the library that all of them use.

    python3 screen-reader.py PROGRAM

PROGRAM is the example `window` of organza-desktop. It needs a session bus and a display.
"""

import subprocess
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib  # noqa: E402

events = []


def until(what, find):
    """What `find` gives once that is something. Nothing within 20 seconds ends the test."""
    end = time.monotonic() + 20
    while time.monotonic() < end:
        while GLib.MainContext.default().iteration(False):
            pass
        try:
            found = find()
        except GLib.Error as error:
            found, last = None, error
            print(f"{what}: {last.message}")
        if found:
            print(f"ok: {what}")
            return found
        time.sleep(0.05)
    sys.exit(f"it never happened: {what}. The events: {events}")


def set_enabled(on):
    """Says to all programs that somebody wants to know what they show."""
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    body = GLib.Variant("(ssv)", ("org.a11y.Status", "IsEnabled", GLib.Variant("b", on)))
    place = ("org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "Set")
    bus.call_sync(*place, body, None, Gio.DBusCallFlags.NONE, 5000, None)


def program():
    """The program that the test started, as it hangs from the desktop."""
    desktop = Atspi.get_desktop(0)
    desktop.clear_cache()
    children = [desktop.get_child_at_index(at) for at in range(desktop.get_child_count())]
    return next((child for child in children if child and child.get_name() == "window"), None)


def below(node):
    yield node
    for at in range(node.get_child_count()):
        yield from below(node.get_child_at_index(at))


def one(role, name=None, at=0):
    """The node of a role, by its name or its place among those of the role."""

    def find():
        same = [node for node in below(program()) if node.get_role() == role]
        same = [node for node in same if name is None or node.get_name() == name]
        return same[at] if len(same) > at else None

    return until(f"a node: {role.value_nick} {name or at}", find)


def said(kind, name):
    return any(event == (kind, name) for event in events)


def main():
    window = subprocess.Popen(sys.argv[1:])
    try:
        time.sleep(2)
        assert window.poll() is None, "the window goes on"
        set_enabled(True)
        Atspi.init()
        found = until("the program on the bus", program)
        assert found.get_role() == Atspi.Role.APPLICATION
        assert found.get_toolkit_name() == "Organza", found.get_toolkit_name()

        listener = Atspi.EventListener.new(lambda event: events.append((event.type, event.source.get_name())))
        for kind in ["object:state-changed", "object:text-changed", "object:property-change", "object:children-changed"]:
            assert listener.register(kind), kind

        frame = one(Atspi.Role.FRAME, "Widgets")
        assert frame.get_state_set().contains(Atspi.StateType.SHOWING)

        save = one(Atspi.Role.PUSH_BUTTON, "Save")
        place = save.get_component_iface().get_extents(Atspi.CoordType.SCREEN)
        assert place.width > 20 and place.height > 10, (place.width, place.height)
        middle = (place.x + place.width // 2, place.y + place.height // 2)
        there = frame.get_component_iface().get_accessible_at_point(*middle, Atspi.CoordType.SCREEN)
        assert there.get_name() == "Save", there.get_name()

        letter = one(Atspi.Role.CHECK_BOX, "Newsletter")
        checked = Atspi.StateType.CHECKED
        assert not letter.get_state_set().contains(checked)
        assert letter.get_action_iface().get_n_actions() == 1
        letter.get_action_iface().do_action(0)
        until("a checked box", lambda: letter.get_state_set().contains(checked))
        until("the event of it", lambda: said("object:state-changed:checked", "Newsletter"))

        slider = one(Atspi.Role.SLIDER).get_value_iface()
        assert slider.get_current_value() == 0
        slider.set_current_value(0.5)
        until("a moved slider", lambda: abs(slider.get_current_value() - 0.5) < 0.05)

        field = one(Atspi.Role.ENTRY, at=1)
        words = field.get_text_iface()
        assert Atspi.Text.get_text(words, 0, -1) == "Ada Lovelace"
        part = Atspi.Text.get_string_at_offset(words, 5, Atspi.TextGranularity.WORD)
        assert (part.content, part.start_offset, part.end_offset) == ("Lovelace", 4, 12), part.content
        assert field.get_component_iface().grab_focus()
        focused = Atspi.StateType.FOCUSED
        field.get_editable_text_iface().set_text_contents("Grace")
        until("another text", lambda: Atspi.Text.get_text(words, 0, -1) == "Grace")
        print("the states of the input:", [state.value_nick for state in field.get_state_set().get_states()], focused)

        set_enabled(False)
        until("a program that hides", lambda: program() is None)
        set_enabled(True)
        until("a program that is back", program)
        window.terminate()
        window.wait()
        until("a program that has gone", lambda: program() is None)
    finally:
        window.kill()


main()
