#!/bin/sh
# Installs the package built for this system, starts the app, and removes it again. Run by
# .github/workflows/installers.yml as root in a throwaway container, with the release files
# in the folder given. It changes the system it runs on.
set -eu
cd "$1"
version=$2
if command -v apt-get >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update
  apt-get install -y "./ClaudeCodeToys_${version}_linux_$(dpkg --print-architecture).deb" xvfb xauth dbus
  channel=deb
elif command -v dnf >/dev/null; then
  dnf install -y "./ClaudeCodeToys_${version}_linux_$(uname -m).rpm" xorg-x11-server-Xvfb xorg-x11-xauth dbus-daemon which
  channel=rpm
else
  # Arch: build the package from the recipe and the .deb beside it, as a user would.
  pacman -Syu --noconfirm --needed base-devel xorg-server-xvfb xorg-xauth dbus
  useradd -m builder
  mkdir /tmp/build
  cp PKGBUILD ClaudeCodeToys_"${version}"_linux_*.deb /tmp/build/
  chown -R builder /tmp/build
  echo 'builder ALL=(ALL) NOPASSWD: /usr/bin/pacman' >/etc/sudoers.d/builder
  (cd /tmp/build && su builder -c 'makepkg -si --noconfirm')
  channel=aur
fi

# Still running when the time is up is the pass.
code=0
WEBKIT_DISABLE_COMPOSITING_MODE=1 timeout 30 xvfb-run -a dbus-run-session -- ClaudeCodeToys || code=$?
test "$code" = 124
data="$HOME/.local/share/io.github.r44gh4v.claudecodetoys"
grep -rE "channel=\"?$channel" "$data/logs"
for text in LICENSE.txt NOTICE.txt THIRD_PARTY_NOTICES.txt; do
  test -s "/usr/lib/ClaudeCodeToys/licences/$text"
done

case $channel in
  deb) apt-get remove -y "$(dpkg -S /usr/bin/ClaudeCodeToys | cut -d: -f1)" ;;
  rpm) dnf remove -y "$(rpm -qf --qf '%{NAME}' /usr/bin/ClaudeCodeToys)" ;;
  aur) pacman -Rns --noconfirm claudecodetoys-bin ;;
esac
test ! -e /usr/bin/ClaudeCodeToys
test ! -e /usr/lib/ClaudeCodeToys
