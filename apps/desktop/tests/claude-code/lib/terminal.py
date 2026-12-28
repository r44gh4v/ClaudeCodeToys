# Runs a program on a pseudo-terminal, as in a person's terminal, until a file
# holds a given text or the time is up; then stops it and prints what it drew.
# For the parts of Claude Code that only an interactive session has. Unix only:
# Python's standard library has no pseudo-terminal for Windows.
import os
import pty
import select
import signal
import sys
import time

wanted, text, seconds, program, *arguments = sys.argv[1:]


def found():
    try:
        with open(wanted, "rb") as file:
            return text.encode() in file.read()
    except FileNotFoundError:
        return False


child, terminal = pty.fork()
if child == 0:
    os.execv(program, [program, *arguments])
drawn = b""
until = time.monotonic() + float(seconds)
while time.monotonic() < until and not found():
    if select.select([terminal], [], [], 0.2)[0]:
        try:
            drawn += os.read(terminal, 65536)
        except OSError:
            break
# The program leads a process group of its own on the new terminal.
os.killpg(child, signal.SIGKILL)
os.waitpid(child, 0)
sys.stdout.buffer.write(drawn)
