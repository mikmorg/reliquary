#!/bin/bash
# Switching the computer on: a screen, a session, and whatever starts by itself.
if [ "$(id -u)" = 0 ]; then
  cp /ca/ca.crt /usr/local/share/ca-certificates/family-test.crt && update-ca-certificates >/dev/null 2>&1
  mkdir -p /run/user/1000 && chown person: /run/user/1000 && chmod 700 /run/user/1000
  rm -f /tmp/.X0-lock /tmp/.X11-unix/X0
  chown person: /home/person
  # an ordinary home connection sends far more slowly than it receives
  tc qdisc add dev eth0 root tbf rate "${UPLOAD:-60mbit}" burst 64k latency 400ms || echo 'could not slow the connection'
  exec setpriv --reuid=1000 --regid=1000 --init-groups env HOME=/home/person USER=person XDG_RUNTIME_DIR=/run/user/1000 "$0"
fi
cd ~; mkdir -p Pictures Documents Desktop Videos Downloads Music .config
Xvfb :0 -screen 0 1280x1000x24 -nolisten tcp >/dev/null 2>&1 &
for _ in $(seq 50); do xdpyinfo >/dev/null 2>&1 && break; sleep 0.1; done
eval "$(dbus-launch --sh-syntax)"
export DBUS_SESSION_BUS_ADDRESS
# there is no graphics card and no FUSE in a container
export LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 APPIMAGE_EXTRACT_AND_RUN=1 GTK_A11Y=atspi GNOME_ACCESSIBILITY=1 NO_AT_BRIDGE=0 XDG_CURRENT_DESKTOP=openbox
export -p | grep -E "DBUS_|LIBGL|WEBKIT|APPIMAGE_|GTK_|GNOME_|NO_AT|XDG_|DISPLAY|HOME|USER" > /tmp/session-env
/usr/libexec/at-spi-bus-launcher --launch-immediately >/dev/null 2>&1 &
sleep 0.5
gdbus call --session -d org.a11y.Bus -o /org/a11y/bus -m org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled '<true>' >/dev/null 2>&1
/desk/shell.py >/tmp/shell.log 2>&1 &
openbox >/dev/null 2>&1 &
xsetroot -solid '#5b7083' 2>/dev/null
sleep 1
for f in ~/.config/autostart/*.desktop; do
  [ -f "$f" ] && (gio launch "$f" >>/tmp/app.log 2>&1 || gtk-launch "$(basename "$f")" >>/tmp/app.log 2>&1) &
done
touch /tmp/ready
while true; do sleep 1; done
