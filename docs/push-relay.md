# The push relay (`hydra-push`)

The server that hands a desktop Hydra's trigger alerts to Apple, for
HydraFE's banners. It runs on the author's VPS beside blue-tracker, behind
the nginx that already serves `blue-tracker.gs-game.uk`. The crate's
docs (`crates/hydra-push/src/lib.rs`) say what it does. This page says how
to put it there.

Hydra's releases never build it: they build `-p hydra` alone.

## What it needs from Apple

1. In the developer portal, the App ID `dev.hydrafe`: **Push Notifications**
   on.
2. Keys → **+** → **Apple Push Notifications service (APNs)**. Download the
   `.p8` (it can be downloaded once), and note its **Key ID** and the
   **Team ID**.
3. HydraFE rebuilt with the `aps-environment` entitlement, and sent to
   TestFlight. TestFlight builds use Apple's production host. A build run
   from Xcode uses the sandbox, and says so in what it pairs.

## Build

On the Linux runner, or the VPS itself (Ubuntu needs `pkg-config` and
`libssl-dev`):

```sh
cargo build --release -p hydra-push
# target/release/hydra-push
```

## Install

```sh
sudo useradd --system --home /var/lib/hydra-push --shell /usr/sbin/nologin hydra-push
sudo install -d -o hydra-push -g hydra-push -m 700 /var/lib/hydra-push
sudo install -d -m 755 /etc/hydra-push
sudo install -m 755 hydra-push /usr/local/bin/hydra-push
sudo install -o root -g hydra-push -m 640 AuthKey_XXXXXXXXXX.p8 /etc/hydra-push/
```

`/etc/hydra-push/config.toml`:

```toml
listen = "127.0.0.1:8787"
team_id = "YOURTEAMID"
key_id = "XXXXXXXXXX"
key_file = "/etc/hydra-push/AuthKey_XXXXXXXXXX.p8"
topic = "dev.hydrafe"
state = "/var/lib/hydra-push"
```

`/etc/systemd/system/hydra-push.service`:

```ini
[Unit]
Description=Hydra push relay
After=network-online.target
Wants=network-online.target

[Service]
User=hydra-push
Group=hydra-push
ExecStart=/usr/local/bin/hydra-push /etc/hydra-push/config.toml
Restart=on-failure
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/hydra-push
PrivateTmp=true

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now hydra-push
journalctl -u hydra-push -f
```

## nginx

In `/etc/nginx/sites-available/discord-viewer`, in the first `server`
block, the one for `blue-tracker.gs-game.uk` with its `listen 443 ssl`,
add this after its `location /` block:

```nginx
location /hydra-push/ {
    proxy_pass http://127.0.0.1:8787/;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    client_max_body_size 16k;
}
```

```sh
sudo nginx -t && sudo systemctl reload nginx
curl -i https://blue-tracker.gs-game.uk/hydra-push/health   # 200
```

## Endpoints

| Ask | With | Answer |
|---|---|---|
| `POST /hydra-push/register` | | `201 {"desktop": "<token>"}`; 5 at once, then 1 a minute, by address |
| `DELETE /hydra-push/register` | `Authorization: Bearer <token>` | `204` |
| `POST /hydra-push/push` | the token; `{"device", "sandbox", "sealed", "collapse"}` | `202`; `410` when the phone's token is gone; `429` past the rate |
| `GET /hydra-push/health` | | `200` |

A desktop may push 20 at once, then 30 a minute. A phone may be pushed 10
at once, then 20 a minute.

## What it keeps

`/var/lib/hydra-push/desktops.json`: each desktop token's SHA-256 and when
it registered, nothing else. The alerts pass through sealed and are never
written.
