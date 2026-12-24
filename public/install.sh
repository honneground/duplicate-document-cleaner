#!/bin/sh
set -eu

REPO="honneground/duplicate-document-cleaner"
PAGES_URL="https://honneground.github.io/duplicate-document-cleaner"
METHOD="${DFC_METHOD:-auto}"
VERSION="${DFC_VERSION:-}"
APP_NAME="Duplicate Document Cleaner.app"

TMP_DIR=""
MOUNT_DIR=""

die() {
  printf 'Error: %s\n' "$1" >&2
  exit 1
}

have_cmd() {
  command -v "$1" >/dev/null 2>&1
}

cleanup() {
  if [ -n "$MOUNT_DIR" ] && have_cmd hdiutil; then
    hdiutil detach "$MOUNT_DIR" -quiet >/dev/null 2>&1 || hdiutil detach "$MOUNT_DIR" -force -quiet >/dev/null 2>&1 || true
    MOUNT_DIR=""
  fi
  if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
    rm -rf "$TMP_DIR"
  fi
}

trap cleanup EXIT

fetch() {
  url="$1"
  out="$2"
  if have_cmd curl; then
    curl -fsSL -H "User-Agent: duplicate-document-cleaner-installer" "$url" -o "$out"
  elif have_cmd wget; then
    wget -qO "$out" --header="User-Agent: duplicate-document-cleaner-installer" "$url"
  else
    die "Neither curl nor wget is available."
  fi
}

fetch_stdout() {
  url="$1"
  if have_cmd curl; then
    curl -fsSL -H "User-Agent: duplicate-document-cleaner-installer" "$url"
  elif have_cmd wget; then
    wget -qO- --header="User-Agent: duplicate-document-cleaner-installer" "$url"
  else
    die "Neither curl nor wget is available."
  fi
}

resolve_version() {
  if [ -n "$VERSION" ]; then
    return
  fi
  API_URL="https://api.github.com/repos/${REPO}/releases/latest"
  VERSION="$(fetch_stdout "$API_URL" | tr -d '\r\n' | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')"
  if [ -z "$VERSION" ]; then
    die "Could not determine the latest release version from GitHub."
  fi
}

OS="$(uname -s)"
RAW_ARCH="$(uname -m)"

if [ "$OS" = "Darwin" ]; then
  if [ "$RAW_ARCH" = "x86_64" ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = "1" ]; then
    RAW_ARCH="arm64"
  fi
  if [ "$RAW_ARCH" != "arm64" ]; then
    die "macOS builds currently require Apple Silicon (arm64)."
  fi

  resolve_version
  TMP_DIR="$(mktemp -d)"
  BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
  ASSET="duplicate-document-cleaner-${VERSION}-macos-arm64.dmg"
  DMG_PATH="${TMP_DIR}/${ASSET}"
  MOUNT_DIR="${TMP_DIR}/mnt"

  printf 'Downloading %s...\n' "$ASSET"
  fetch "${BASE_URL}/${ASSET}" "$DMG_PATH"

  mkdir -p "$MOUNT_DIR"
  hdiutil attach "$DMG_PATH" -nobrowse -readonly -mountpoint "$MOUNT_DIR" >/dev/null

  if [ ! -d "${MOUNT_DIR}/${APP_NAME}" ]; then
    die "Expected '${APP_NAME}' inside ${ASSET}."
  fi

  if [ -n "${DFC_INSTALL_DIR:-}" ]; then
    INSTALL_DIR="$DFC_INSTALL_DIR"
  elif [ -d /Applications ] && [ -w /Applications ]; then
    INSTALL_DIR="/Applications"
  elif [ -n "${HOME:-}" ]; then
    INSTALL_DIR="${HOME}/Applications"
  else
    die "HOME environment variable is not set."
  fi

  TARGET_APP="${INSTALL_DIR}/${APP_NAME}"
  mkdir -p "$INSTALL_DIR"
  rm -rf "$TARGET_APP"
  ditto "${MOUNT_DIR}/${APP_NAME}" "$TARGET_APP"
  if have_cmd xattr; then
    xattr -cr "$TARGET_APP" 2>/dev/null || true
  fi

  hdiutil detach "$MOUNT_DIR" -quiet >/dev/null 2>&1 || hdiutil detach "$MOUNT_DIR" -force -quiet >/dev/null 2>&1 || true
  MOUNT_DIR=""

  printf 'Installed Duplicate Document Cleaner %s (arm64) to %s\n' "$VERSION" "$TARGET_APP"
  exit 0
fi

if [ "$OS" != "Linux" ]; then
  die "This installer only supports macOS and Linux (detected: $OS)."
fi

case "$RAW_ARCH" in
  x86_64|amd64) ARCH="x64" ;;
  aarch64|arm64) ARCH="arm64" ;;
  *) die "Unsupported Linux architecture: $RAW_ARCH" ;;
esac

resolve_version

case "$METHOD" in
  auto)
    if have_cmd apt-get && have_cmd dpkg; then
      METHOD="deb"
    else
      METHOD="appimage"
    fi
    ;;
  deb|appimage) ;;
  *) die "Invalid DFC_METHOD '$METHOD' (expected auto, deb, or appimage)." ;;
esac

TMP_DIR="$(mktemp -d)"
BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"

if [ "$METHOD" = "deb" ]; then
  ASSET="duplicate-document-cleaner-${VERSION}-linux-${ARCH}.deb"
  DEB_PATH="${TMP_DIR}/${ASSET}"
  printf 'Downloading %s...\n' "$ASSET"
  fetch "${BASE_URL}/${ASSET}" "$DEB_PATH"

  if [ "$(id -u)" -eq 0 ]; then
    apt-get install -y "$DEB_PATH"
  elif have_cmd sudo; then
    if ! sudo apt-get install -y "$DEB_PATH"; then
      die "Failed to install .deb with sudo. You can retry without root using: curl -fsSL ${PAGES_URL}/install.sh | DFC_METHOD=appimage sh"
    fi
  else
    die "sudo is required to install a .deb package. Retry using: curl -fsSL ${PAGES_URL}/install.sh | DFC_METHOD=appimage sh"
  fi
  printf 'Installed Duplicate Document Cleaner %s (%s) via .deb.\n' "$VERSION" "$ARCH"
else
  if [ -z "${HOME:-}" ]; then
    die "HOME environment variable is not set."
  fi
  ASSET="duplicate-document-cleaner-${VERSION}-linux-${ARCH}.AppImage"
  TARGET_BIN="${HOME}/.local/bin/duplicate-document-cleaner.AppImage"
  ICON_PATH="${HOME}/.local/share/icons/hicolor/192x192/apps/duplicate-document-cleaner.png"
  DESKTOP_PATH="${HOME}/.local/share/applications/duplicate-document-cleaner.desktop"

  mkdir -p "$(dirname "$TARGET_BIN")" "$(dirname "$ICON_PATH")" "$(dirname "$DESKTOP_PATH")"
  printf 'Downloading %s...\n' "$ASSET"
  fetch "${BASE_URL}/${ASSET}" "${TMP_DIR}/${ASSET}"
  mv -f "${TMP_DIR}/${ASSET}" "$TARGET_BIN"
  chmod 0755 "$TARGET_BIN"

  fetch "${PAGES_URL}/icons/icon-192.png" "$ICON_PATH" 2>/dev/null || true

  cat > "$DESKTOP_PATH" <<EOF
[Desktop Entry]
Type=Application
Name=Duplicate Document Cleaner
Comment=Find and safely remove exact duplicate files
Exec="${TARGET_BIN}"
Icon=duplicate-document-cleaner
Categories=Utility;FileTools;
Terminal=false
EOF

  if have_cmd update-desktop-database; then
    update-desktop-database "$(dirname "$DESKTOP_PATH")" >/dev/null 2>&1 || true
  fi

  printf 'Installed Duplicate Document Cleaner %s (%s) to %s\n' "$VERSION" "$ARCH" "$TARGET_BIN"
fi
