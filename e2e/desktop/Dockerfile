# A relative's Linux computer: a screen, a window manager, a web browser, a file
# manager, and somebody at the mouse and keyboard (desk.py). Nothing of
# Reliquary is in it: it is downloaded by invitation, as at a relative's.
ARG BASE=debian:trixie-slim
FROM ${BASE}
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
    xvfb openbox dbus dbus-x11 at-spi2-core python3 python3-gi gir1.2-atspi-2.0 xdotool imagemagick x11-utils procps ca-certificates curl \
    libgtk-3-0 libgtk-3-bin librsvg2-common libgl1 libegl1 libgbm1 libglib2.0-bin fonts-dejavu-core fonts-noto-color-emoji shared-mime-info \
    xdg-utils desktop-file-utils pcmanfm libgpg-error0 libgles2 file iproute2 >/dev/null \
 && (apt-get install -y -qq --no-install-recommends firefox-esr >/dev/null 2>&1 || true) && rm -rf /var/lib/apt/lists/* \
 && (userdel --remove ubuntu 2>/dev/null || true) && useradd --create-home --uid 1000 --shell /bin/bash person
# folders open in the file manager, as on any desktop
RUN mkdir -p /etc/xdg && printf '[Default Applications]\ninode/directory=pcmanfm.desktop\n' > /etc/xdg/mimeapps.list
COPY policies.json /usr/lib/firefox-esr/distribution/policies.json
COPY desk.py shell.py session.sh /desk/
RUN chmod +x /desk/*
ENV DISPLAY=:0 LANG=C.UTF-8 PATH=/desk:/usr/local/bin:/usr/bin:/bin:/usr/sbin
ENTRYPOINT ["/desk/session.sh"]
