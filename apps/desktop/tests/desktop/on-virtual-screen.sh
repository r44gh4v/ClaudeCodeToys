#!/bin/sh
# Starts a window manager on the virtual screen, so that windows can be
# minimised, then runs the command.
fluxbox >/dev/null 2>&1 &
sleep 2
export NO_AT_BRIDGE=1 GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1
exec "$@"
