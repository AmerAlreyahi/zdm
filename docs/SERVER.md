# ZDM Server

One place for files on a server of your own. You give each person the folders they may see, and they open them from ZDM or FileZilla. The server also
downloads by itself while your computer is off. No account, no cloud.

> [!NOTE]
> ZDM Server is new. Keep a backup of what matters: a server is no backup.

## Install

Choose **one** of the three ways. On ZerOS it is the first one, and nothing has to be typed in a terminal to install it.

### On ZerOS

1. Open [the recipe](https://raw.githubusercontent.com/AmerAlreyahi/zdm/main/packaging/zeros/docker-compose.yml) in your browser, select everything and copy it.
2. In ZerOS open the **Store**, then **Custom apps** and **Create custom app**. Choose **Compose file**.
3. Write `ZDM Server` as the title and `zdm-server` as the app ID, and paste the recipe into the empty field.
4. Other folders to share? Add three lines under `volumes` for each: ZDM Server sees nothing else.
5. Press **Review**, then **Install app**. ZerOS mentions the shared folders.
6. Press **Open**. The page lies behind the sign-in of ZerOS and also asks for its key, once in each browser. **After the installation** this shows it,
   in the **Terminal** of ZerOS:

```bash
sudo docker exec zdm-server zdm-server page
```

On the page, share `/shares/Downloads` and the others. Invitations carry the address you opened the page with.

### On Debian or Ubuntu

Debian 12, Ubuntu 22.04 or newer. Install it in a virtual machine, never on the host of your virtual machines, because that can reach the disk of
each of them. First download the package, then install it. On a Raspberry Pi write `arm64` instead of `amd64`:

```bash
curl -fLO https://github.com/AmerAlreyahi/zdm/releases/download/v0.2.0/zdm-server_0.2.0_amd64.deb
sudo apt install ./zdm-server_0.2.0_amd64.deb
```

It runs from now on, also after a restart, as a user of its own that may do nothing else on this server.

### With Docker alone

Make a folder for it and download the recipe into that folder:

```bash
mkdir -p ~/zdm-server/data && cd ~/zdm-server
curl -fLO https://raw.githubusercontent.com/AmerAlreyahi/zdm/main/packaging/docker/docker-compose.yml
```

Change the folders in `docker-compose.yml` to yours. The user 1000 must be able to write in them. Then, in the same folder:

```bash
sudo chown 1000:1000 data && docker compose up -d
```

`docker exec zdm-server zdm-server page` shows the key. The page is only on the server itself, since it isn't encrypted: open it through SSH, as below.

## Open its page

On ZerOS press **Open**, as above. Everywhere else the page is only on the server itself. This shows its address with the key:

```bash
sudo zdm-server page
```

From your own computer, open a tunnel first, and then that address in your browser:

```bash
ssh -L 7420:127.0.0.1:7420 you@your-server
```

The key opens everything, so treat it like a password. `sudo zdm-server new-key` makes a new one; then `sudo systemctl restart zdm-server`.

## Share a folder

ZDM Server can only open folders its user may open. For a new one:

```bash
sudo install -d -o zdm-server -g zdm-server /srv/films
```

For one that belongs to somebody else, give it access and leave the rest as it is (`sudo apt install acl` if `setfacl` is missing):

```bash
sudo setfacl -R -m u:zdm-server:rwX -m d:u:zdm-server:rwX /srv/photos
```

Whole disks, folders of the system and whole or hidden folders of a person can't be shared.

## Let people in

- **With ZDM:** add somebody on the page and send them the invitation. They paste it in **Servers**, **Add a server**. Do the same for yourself.
  First write under **Settings** how people reach the server, for example `192.168.1.5`: the invitation carries that address.
- **With FileZilla:** switch it on in the settings, then make a password for that person.
  Files appear only when they are whole. An upload that broke off leaves nothing behind, so FileZilla sends that file again from the start.

People at home reach the server under its address there. From outside, use Tailscale or another private network instead of opening your router.

| Port | For |
|---|---|
| 7422 | ZDM, with the key of each computer |
| 7423 | FileZilla, with name and password. Off until you switch it on |
| 7420 | The page. Only on the server itself |

## Jellyfin

Give ZDM Server the folder where Jellyfin has its films. In Jellyfin make a key under **Dashboard**, **API Keys**, and write it with the address of
Jellyfin in the settings of the page. From then on Jellyfin looks for new films after each download.

## Transmission

ZDM Server doesn't load torrents itself. Write the address of your Transmission, and its name and password, in the settings of the page. Then magnet
links under **Add a link** go to it, and its torrents stand in the list of downloads. They go into Transmission's own folder; share that one too if
people should get them. Transmission has to let the server in: `rpc-whitelist` in its settings.

## What is where

- `/var/lib/zdm-server`: people, keys and the log. Only its own user can read it.
- `/etc/default/zdm-server`: other ports.
- `journalctl -u zdm-server`: what the program itself says.
- `.zdm-bin` in each shared folder: what people deleted or replaced, for 30 days.

`sudo apt remove zdm-server` keeps the people for later, `sudo apt purge zdm-server` deletes them. Your shared folders always stay.

How it is kept safe: [security](security/SECURITY.md).
