#!/usr/bin/env bash
set -e

if [ "$EUID" -ne 0 ]; then
  echo "Please run as root: sudo bash server/setup.sh"
  exit 1
fi

ARCH=$(uname -m)
case "$ARCH" in
  x86_64)  SB_ARCH="amd64" ;;
  aarch64) SB_ARCH="arm64" ;;
  *) echo "Unsupported architecture: $ARCH"; exit 1 ;;
esac

SB_VER="1.11.0"
DOWNLOAD_URL="https://github.com/SagerNet/sing-box/releases/download/v${SB_VER}/sing-box-${SB_VER}-linux-${SB_ARCH}.tar.gz"

echo "[1/4] Installing sing-box v${SB_VER}..."
apt-get update -qq && apt-get install -y -qq curl tar openssl > /dev/null
TMP_DIR=$(mktemp -d)
curl -fsSL "$DOWNLOAD_URL" -o "$TMP_DIR/sing-box.tar.gz"
tar -xzf "$TMP_DIR/sing-box.tar.gz" -C "$TMP_DIR"
install -m 755 "$TMP_DIR"/sing-box-*/sing-box /usr/local/bin/sing-box
rm -rf "$TMP_DIR"

echo "[2/4] Generating UUID & Reality Keys..."
UUID=$(sing-box generate uuid)
KEYS=$(sing-box generate reality-keypair)
PRIVATE_KEY=$(echo "$KEYS" | awk '/PrivateKey:/ {print $2}')
PUBLIC_KEY=$(echo "$KEYS" | awk '/PublicKey:/ {print $2}')
SHORT_ID=$(openssl rand -hex 4)
SNI="www.microsoft.com"
SERVER_IP=$(curl -4 -s https://api.ipify.org)

echo "[3/4] Writing /etc/sing-box/config.json..."
mkdir -p /etc/sing-box
cat <<JSON > /etc/sing-box/config.json
{
  "log": { "level": "warn", "timestamp": true },
  "inbounds": [
    {
      "type": "vless",
      "tag": "vless-in",
      "listen": "::",
      "listen_port": 443,
      "users": [
        { "uuid": "${UUID}", "flow": "xtls-rprx-vision" }
      ],
      "tls": {
        "enabled": true,
        "server_name": "${SNI}",
        "reality": {
          "enabled": true,
          "handshake": { "server": "${SNI}", "server_port": 443 },
          "private_key": "${PRIVATE_KEY}",
          "short_id": ["${SHORT_ID}"]
        }
      }
    }
  ],
  "outbounds": [
    { "type": "direct", "tag": "direct" }
  ]
}
JSON

echo "[4/4] Enabling systemd service..."
cat <<SVC > /etc/systemd/system/sing-box.service
[Unit]
Description=sing-box service
After=network.target nss-lookup.target

[Service]
ExecStart=/usr/local/bin/sing-box run -c /etc/sing-box/config.json
Restart=on-failure
RestartSec=5s
LimitNOFILE=1048576

[Install]
WantedBy=multi-user.target
SVC

systemctl daemon-reload
systemctl enable --now sing-box

if command -v ufw >/dev/null 2>&1 && ufw status | grep -q "Status: active"; then
  ufw allow 443/tcp >/dev/null
fi

VLESS_LINK="vless://${UUID}@${SERVER_IP}:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=${SNI}&fp=chrome&pbk=${PUBLIC_KEY}&sid=${SHORT_ID}&type=tcp#Bemahyar-Server"

echo ""
echo "=========================================="
echo "Server Ready! Import this link in RustProxy:"
echo ""
echo "${VLESS_LINK}"
echo "=========================================="
