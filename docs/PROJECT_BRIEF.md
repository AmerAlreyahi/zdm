# Zero Download Manager: brief (25 December 2026, approved by the owner)

ZDM is the short form.

**Problem:** browsers download slowly over one connection and lose big files when something breaks. Download managers that do better
look old, and none also handles servers and one's own home server well.
**Users:** anyone who downloads big files; people with web servers or a NAS; people and small companies with a central server (ZerOS or Linux).
**Outcome:** a 5 GB download survives a closed window, a lost connection and a restart, and arrives checked, without the user doing anything.
**Not doing:** accounts or tracking; protected streaming films; our own torrent engine before 1.0; phones; running commands on other people's
computers.
**Constraints:** Rust and Iced; Windows, macOS and Linux; the source can be read but not reused (see LICENSE); works without a server; English and Arabic; updates
itself from the first version.
**Riskiest parts:** 1. sharing folders safely in ZDM Server ([SECURITY.md](security/SECURITY.md)). 2. Firefox has no event to take a download over before it starts: tried in 0.2.0 before anything else there.
3. The terminal in Iced: tried in 0.3.0 before anything else there.
**Profile:** app (recommended: it keeps people's files and passwords, so it needs the full process).

| Measure | Target | Today |
|---|---|---|
| Downloads that finish correctly after the network is cut 10 times | 100 of 100 | Not measured |
| Update from 0.1.0 to the next version on Windows, macOS and Linux | Works by itself on all three | No code |
| Processor use in the tray with nothing running | Under 0.5% | No code |
| Speed against Free Download Manager, same file and connections | Same or better | Not measured |
| Ways out of a shared folder | 0 in our own test and an outside test | No code |

Design: [design/README.md](../design/README.md). Architecture: [ARCHITECTURE.md](../ARCHITECTURE.md). Plan: [roadmap.json](roadmap.json).
