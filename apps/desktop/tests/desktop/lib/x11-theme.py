"""Prints the light or dark a window's title bar is drawn in: GTK marks a dark one with _GTK_THEME_VARIANT."""
import ctypes as c
import sys

x = c.CDLL("libX11.so.6")
x.XOpenDisplay.restype = c.c_void_p
x.XInternAtom.restype = c.c_ulong
x.XInternAtom.argtypes = [c.c_void_p, c.c_char_p, c.c_int]
x.XGetWindowProperty.argtypes = [c.c_void_p, c.c_ulong, c.c_ulong, c.c_long, c.c_long, c.c_int, c.c_ulong,
                                 c.POINTER(c.c_ulong), c.POINTER(c.c_int), c.POINTER(c.c_ulong), c.POINTER(c.c_ulong), c.POINTER(c.c_char_p)]

display = x.XOpenDisplay(None)
kind, size, count, rest, value = c.c_ulong(), c.c_int(), c.c_ulong(), c.c_ulong(), c.c_char_p()
status = x.XGetWindowProperty(display, int(sys.argv[1]), x.XInternAtom(display, b"_GTK_THEME_VARIANT", 0), 0, 16, 0, 0,
                              c.byref(kind), c.byref(size), c.byref(count), c.byref(rest), c.byref(value))
if status != 0:
    sys.exit("the window's properties could not be read")
print("dark" if value.value == b"dark" else "light")
