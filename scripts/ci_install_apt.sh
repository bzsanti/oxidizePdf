#!/usr/bin/env bash
set -euo pipefail

. /etc/os-release
mirror=https://mirrors.edge.kernel.org/ubuntu
if curl --fail --location --connect-timeout 10 --max-time 30 --output /dev/null \
  "${mirror}/dists/${VERSION_CODENAME}/InRelease"; then
  printf '%s\n' "$mirror" | sudo tee /etc/apt/apt-mirrors.txt
else
  printf 'APT mirror %s is unavailable; using the runner default\n' "$mirror" >&2
fi

apt_options=(-o Acquire::Retries=2 -o Acquire::http::Timeout=15 -o Acquire::https::Timeout=15)
sudo apt-get update -o APT::Update::Error-Mode=any "${apt_options[@]}"
sudo apt-get install -y "${apt_options[@]}" "$@"
