#!/bin/bash
# Runs inside Arch Linux: builds the recipe the way a person would, installs it and opens the app.
# arch.sh <version>, with the tarball in the current folder
set -euxo pipefail
pacman -Syu --noconfirm --needed base-devel xorg-server-xvfb openbox vulkan-swrast imagemagick xdotool xorg-xwininfo > /dev/null
useradd -m me
echo 'me ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/me
cp -r aur /home/me/aur
# the release is not out yet, so the recipe gets the file it would download
cp "codebug-$1-linux-x86_64.tar.gz" /home/me/aur/
sed -i "s/^pkgver=.*/pkgver=$1/; s/^sha256sums=.*/sha256sums=('SKIP')/" /home/me/aur/PKGBUILD
chown -R me /home/me
su me -c 'cd ~/aur && makepkg -si --noconfirm'
pacman -Ql codebug-bin
if ldd /usr/bin/codebug | grep 'not found'; then exit 1; fi
mkdir -p linux
cat > /home/me/open.sh <<'E'
openbox & sleep 1
codebug & app=$!
sleep 3; import -window root /tmp/1.png
sleep 5; import -window root /tmp/2.png
id=$(xdotool search --name '^CoDebug$' | tail -1)
xwininfo -id "$id" | grep -E 'Width|Height'; xprop -id "$id" WM_CLASS || true
kill -0 $app
# dragging the title bar has to move the window
xdotool getwindowgeometry "$id"
eval "$(xdotool getwindowgeometry --shell "$id")"
xdotool mousemove $((X+500)) $((Y+20)) mousedown 1; sleep 0.3
for i in 1 2 3 4 5 6 7 8; do xdotool mousemove_relative -- -10 5; sleep 0.05; done
xdotool mouseup 1; sleep 0.5; a=$X
eval "$(xdotool getwindowgeometry --shell "$id")"; echo "dragged by $((X-a))"
[ $((X-a)) -lt 0 ]
xdotool key --window "$id" Return; sleep 3; import -window root /tmp/3.png
# and the X closes it properly
xdotool mousemove $((X+WIDTH-23)) $((Y+23)); sleep 0.3; xdotool click 1; sleep 4
if kill -0 $app; then exit 1; fi
wait $app
E
su me -c 'LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -s "-screen 0 1440x900x24" bash -ex ~/open.sh' || { cp /tmp/?.png linux/ || true; exit 1; }
cp /tmp/?.png linux/
