#!/bin/bash
# A certificate authority of our own, trusted by the desktops only.
set -e; cd "$1"
openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.crt -days 30 -subj "/CN=Family test authority" -addext basicConstraints=critical,CA:TRUE 2>/dev/null
openssl req -newkey rsa:2048 -nodes -keyout archive.key -out archive.csr -subj "/CN=archive.family.test" 2>/dev/null
openssl x509 -req -in archive.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 30 -out archive.crt -extfile <(printf 'subjectAltName=DNS:archive.family.test\nextendedKeyUsage=serverAuth') 2>/dev/null
chmod 644 *
