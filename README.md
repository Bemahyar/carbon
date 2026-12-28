# RustProxy

Lightweight Windows proxy client written in Rust (egui + sing-box) with TUN mode, persistent config/subscription storage, and a one-click server setup script.

## Server Setup (Ubuntu/Debian)

    sudo bash server/setup.sh

## Windows Client
1. Download `RustProxy-Windows-x64.zip` from **Releases** and extract it.
2. Run `rust-proxy.exe` as **Administrator** (required for TUN mode).
3. Import your `vless://` link or subscription URL and click **Connect**.
