#!/bin/sh
# Named in tauri.release.conf.json. The package the bundler makes owns
# /usr/lib/ClaudeCodeToys but not the folder of license texts inside it, so a
# removal would leave both behind, empty. $1 is 0 when the package is removed
# and 1 when it is upgraded.
if [ "$1" = 0 ]; then
  rmdir /usr/lib/ClaudeCodeToys/licences /usr/lib/ClaudeCodeToys 2>/dev/null || :
fi
