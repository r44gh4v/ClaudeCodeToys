#!/bin/sh
# Starts a window manager on the virtual screen, so that windows can be
# minimised, then runs the command. On a real desktop the window manager cannot
# start beside the one that runs there, and nothing is done: the trials type and
# press keys, which would end up in somebody's own windows.
fluxbox >/dev/null 2>&1 &
sleep 2
if ! kill -0 $! 2>/dev/null; then
  echo "no window manager could be started: run this inside xvfb-run" >&2
  exit 1
fi
export CCT_VIRTUAL_SCREEN=1
export NO_AT_BRIDGE=1 GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1
exec "$@"
