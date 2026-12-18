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
# A reachable InRelease probe does not guarantee reachable delivery: on
# 2026-12-17 three jobs died in apt-get update against a kernel.org entry the
# probe had just accepted ("mirror+file ... Cannot initiate the connection").
# Retry once through the archive instead of failing the pipeline.
# Ubuntu ships non-x86 through ports.ubuntu.com; x86 through the archive.
case "$(uname -m)" in
  aarch64|armv7l) fallback=https://ports.ubuntu.com/ubuntu-ports ;;
  *)              fallback=https://archive.ubuntu.com/ubuntu ;;
esac
if ! sudo apt-get update -o APT::Update::Error-Mode=any "${apt_options[@]}"; then
  printf 'APT update failed; retrying once via %s\n' "$fallback" >&2
  printf '%s\n' "$fallback" | sudo tee /etc/apt/apt-mirrors.txt >/dev/null
  sudo apt-get update -o APT::Update::Error-Mode=any "${apt_options[@]}"
fi
# 2026-12-17: the qpdf interop job died in the install phase even after the
# update retry, because the package lists cached a kernel.org mirror whose
# .deb delivery was down. Delivery failures need the same fallback switch.
if ! sudo apt-get install -y "${apt_options[@]}" "$@"; then
  printf 'APT install failed; retrying once via %s\n' "$fallback" >&2
  printf '%s\n' "$fallback" | sudo tee /etc/apt/apt-mirrors.txt >/dev/null
  sudo apt-get update -o APT::Update::Error-Mode=any "${apt_options[@]}"
  sudo apt-get install -y "${apt_options[@]}" "$@"
fi
