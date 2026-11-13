#!/usr/bin/env python3
"""Nested-KWin drag source for the G5b drag-and-drop import check (test-only, never shipped).

Shows a small GTK 4 window titled "searchis-drag-source" whose label offers the given files as
`text/uri-list` when dragged. Prints DRAG_READY once shown and DRAG_END <ok> when a drag finishes.
Usage: drag-source.py <file> [<file>…]   (runs only inside tools/acceptance sessions)
"""
import sys

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gio, GLib, Gtk  # noqa: E402

FILES = [Gio.File.new_for_path(p).get_uri() for p in sys.argv[1:]]


def on_activate(app):
    win = Gtk.ApplicationWindow(application=app, title="searchis-drag-source")
    win.set_default_size(220, 140)
    label = Gtk.Label(label="drag me")
    source = Gtk.DragSource()
    source.set_actions(Gdk.DragAction.COPY)

    def prepare(_source, _x, _y):
        data = ("\r\n".join(FILES) + "\r\n").encode()
        return Gdk.ContentProvider.new_for_bytes("text/uri-list", GLib.Bytes.new(data))

    source.connect("prepare", prepare)
    source.connect("drag-end", lambda _s, _d, deleted: print(f"DRAG_END {deleted}", flush=True))
    label.add_controller(source)
    win.set_child(label)
    win.present()
    print("DRAG_READY", flush=True)


app = Gtk.Application(application_id="io.searchis.AcceptDragSource")
app.connect("activate", on_activate)
app.run([])
