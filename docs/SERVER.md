# ZDM Server

One place for files on a server of your own. You give each person the folders they may see, and they open them from ZDM or FileZilla. The server also
downloads by itself while your computer is off. No account, no cloud.

> [!NOTE]
> ZDM Server is new. Keep a backup of what matters: a server is no backup.

## Install

You need Linux: Debian 12, Ubuntu 22.04 or newer. Install it in a virtual machine, never on the host of your virtual machines, because that can
reach the disk of each of them.

```bash
sudo apt install ./zdm-server_0.1.0_amd64.deb
```

It runs from now on, also after a restart, as a user of its own that may do nothing else on this server.

### On ZerOS, or with Docker

[This recipe](../packaging/zeros/docker-compose.yml) works on a PC and on a Raspberry Pi, from the first release on. Before you start it, add a
line under `volumes` for each folder you want to share: ZDM Server sees nothing else. On the page they are called `/shares/…`.

The page lies behind the sign-in of ZerOS. It also asks for its key, once in each browser. The key stands in the file `page_key` in the folder
`AppData/zdm-server`, which you can open in the file manager, or run `docker exec zdm-server zdm-server page`.

In ZerOS, paste the recipe as your own Compose file. **With plain Docker** it works too: the page is only on the server itself, and you open it
through SSH as below.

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
