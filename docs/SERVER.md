# ZDM Server

One place for files on a server of your own. You give each person the folders they may see, and they open them from ZDM or FileZilla. The server also
downloads by itself while your computer is off. No account, no cloud.

> [!NOTE]
> ZDM Server is new. Keep a backup of what matters: a server is no backup.

## Install

You need Linux: Debian 12, Ubuntu 22.04 or newer. Install it in a virtual machine, never on the host of your virtual machines, because that can
reach the disk of each of them.

```bash
sudo apt install ./zdm-server_0.2.0_amd64.deb
```

It runs from now on, also after a restart, as a user of its own that may do nothing else on this server.

### On ZerOS

From the first release on, on a PC and on a Raspberry Pi:

1. Open the **Store**, then **Custom apps** and **Create custom app**.
2. Call it `ZDM Server` and paste [this recipe](../packaging/zeros/docker-compose.yml). Add a line under `volumes` for each other folder you want to
   share: ZDM Server sees nothing else.
3. Press **Review**, then **Install app**. ZerOS mentions the shared folders.
4. Press **Open**. The page lies behind the sign-in of ZerOS and also asks for its key, once in each browser. In the **Terminal** of ZerOS this shows it:

```bash
sudo docker exec zdm-server zdm-server page
```

On the page, press **Share a folder** and choose `Downloads` and the others. Invitations carry the address you opened the page with.

### With Docker alone

Take [the other recipe](../packaging/docker/docker-compose.yml): with it the page is only on the server itself, since it isn't encrypted. Change the
folders in it to yours, and let the user 1000 write in them:

```bash
mkdir -p data && sudo chown 1000:1000 data && docker compose up -d
```

`docker exec zdm-server zdm-server page` shows the key. Open the page through SSH, as below.

## Open its page

The page is only on the server itself. This shows its address with the key:

```bash
sudo zdm-server page
```

From your own computer, open a tunnel first, and then that address in your browser:

```bash
ssh -L 7420:127.0.0.1:7420 you@your-server
```

The key opens everything, so treat it like a password. `sudo zdm-server new-key` makes a new one; then `sudo systemctl restart zdm-server`.

## Share a folder

On the page, open **Folders** and press **Share a folder**. Walk to the folder, choose it, and give it the name people see. The page shows only folders
that can be shared or that lead to one.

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

- **With ZDM:** add somebody on the page and send them the invitation. They choose **Servers**, **Add a server**, **ZDM Server** in ZDM and paste it there. Do the same for yourself.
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
