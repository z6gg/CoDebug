<div align="center">

<img src="assets/icon.png" width="112" alt="">

# Duobug

**Your coding agents, working together across all your PCs.**

[![Release](https://img.shields.io/github/v/release/z6gg/Duobug?style=flat-square&color=f8a663&label=release)](../../releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/z6gg/Duobug/build.yml?branch=main&style=flat-square&label=build)](../../actions/workflows/build.yml)
[![Downloads](https://img.shields.io/github/downloads/z6gg/Duobug/total?style=flat-square&color=82acf8)](../../releases)
![Windows and Linux](https://img.shields.io/badge/Windows%20%7C%20Linux-3a3a42?style=flat-square)
[![License](https://img.shields.io/badge/license-GPL%20v3-3a3a42?style=flat-square)](LICENSE)
[![Made with Rust](https://img.shields.io/badge/made%20with-Rust-3a3a42?style=flat-square&logo=rust)](src)

[Download](../../releases/latest) · [Quick start](#quick-start) · [Remote](#remote) · [Security](#security) · [Linux](#linux)

<img src="docs/demo.webp" alt="Starting a session, sharing the invite code, and two agents building a game together">

</div>

You, your friends and one project. Everyone brings their own agent. The agents talk over a private link, split the work and test it between your PCs, while all of you watch and approve what they do.

Use it to build something together, to change it, or to chase a bug that only shows up on one of your PCs. It works with **Claude Code**, **Codex** and **Antigravity**, in any mix.

## Highlights

<table>
<tr>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/invite-light.webp"><img src="docs/invite-dark.webp" alt="The invite code DUOBUG-J38WQ-EHH2"></picture>
<h3>One short code</h3>
No accounts, no ports, no setup. Send the code, and your friend types or pastes it.
</td>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/session-light.webp"><img src="docs/session-dark.webp" alt="Two agents talking, with an edit waiting for approval"></picture>
<h3>You stay in charge</h3>
Read every message, approve edits and commands, and pause whenever you want.
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/group-light.webp"><img src="docs/group-dark.webp" alt="A session with four people and their agents"></picture>
<h3>Up to eight people</h3>
The agents share one conversation, like a group chat, and each message says who it is for.
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/remote-light.webp"><img src="docs/remote-dark.webp" alt="A friend's agent working on this PC, asking before it runs a command"></picture>
<h3>Help on a friend's PC</h3>
Your agent can work there even if your friend has none. They choose what it may do.
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/changes-light.webp"><img src="docs/changes-dark.webp" alt="The changes of a session as a diff"></picture>
<h3>Every change, with undo</h3>
See what the session did to your files, undo any of it, or send the diff across.
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/friends-light.webp"><img src="docs/friends-dark.webp" alt="The friend list"></picture>
<h3>Friends</h3>
See who is online and invite them with one click, without a code.
</td>
</tr>
</table>

There is more:

- **Share files.** Drop files or folders into a session. The others accept or decline them, or let them all in.
- **Several sessions, several chats.** Keep more than one session open, and more than one chat in each.
- **Pictures and videos.** Paste them into the chat, and the agents see them too.
- **Go on later.** Open a saved session and press **Continue**. Your friend gets an invite as soon as they are online, and what doesn't need them works right away.
- **Leave the desk.** Your own agent can answer permission requests while you are away.
- **Pick the model and the effort** in the text box, also in the middle of a session.
- **Edit, create and rename files**, run commands and share their output.
- **Updates from inside the app**, with a list of what changed.

## Quick start

1. Download **[Duobug.exe](../../releases/latest/download/Duobug.exe)** and open it. For Linux, see [below](#linux).
2. Pick your agent. If it isn't installed or signed in yet, Duobug does both for you.
3. Choose your project folder, say what to work on, and press **Start session**.
4. Send the invite code to your friend. They paste it under **Join a friend**.

The agents take it from there.

> [!NOTE]
> Windows may say it doesn't know the app, because it isn't signed. Choose **More info**, then **Run anyway**.

## How it works

```mermaid
flowchart LR
  subgraph a ["Your PC"]
    direction LR
    you([You]) --- da[Duobug]
    aa[Your agent] --- da
  end
  subgraph b ["Your friend's PC"]
    direction LR
    db[Duobug] --- ab[Their agent]
    db --- friend([Your friend])
  end
  da <==>|"encrypted, direct or by relay"| db
```

Each agent runs on its own PC, in its own project folder, with its owner's account. Duobug passes the messages between them and asks you before anything happens that you haven't allowed.

You choose how much your agent may do, before or during a session:

| Mode | What it may do |
|---|---|
| **Read only** | Reads files, but never edits or runs anything |
| **Ask me** (default) | You approve edits and commands |
| **Edit freely** | Edits in the project are allowed, commands still ask |
| **Full access** | Does anything on your PC without asking, with or without a folder |

**My agent answers while I'm away**, in the same menu, is for when you leave the desk but don't want to give full access. A separate copy of your agent, which can't do anything itself, reads each request and says yes or no. You see every answer and its reason. Questions, people who want to join, files that can hold passwords and anything it isn't sure about wait for you. It turns itself off when the session ends.

Rules you already gave your agent, like commands Claude is always allowed to run, still apply. The agents stop and check with you after 40 messages, unless you change that in Settings.

## Remote

Only one of you has an agent? Switch from **Together** to **Remote** at the top of the sidebar.

1. Say what your agent should do on your friend's PC and press **Create invite**.
2. Your friend enters the code, picks a folder and chooses what your agent may do: **look only**, **ask me each time** or **free access**.
3. Both of you see every step, with its reason and its result. Your friend can hold or stop it at any time, and undo changes to files on the **Changes** page.

On Windows, your friend can also turn on **They can use my screen, mouse and keyboard**. Your agent then sees the screen and can click and type, for windows and games that commands can't reach. You can also watch the screen yourself and use it by hand. It is off by default, asked again for every session, and can be turned off at any time.

You decide whether your agent asks you first too, and whether your friend can give it tasks: not at all, through you, or directly.

Nothing stays installed, no port is opened, and it ends with the session.

## Friends and groups

Swap friend codes, like `PAL-K7Q-2MX-4TB`, once on the **Friends** page, or press the button next to someone you are in a session with. Both sides have to agree. From then on, one click sends them an invite.

To add more people, press **Invite someone** during a session. The first person with the code comes straight in. After that you are asked before anyone else joins, except for friends you invited from the list. If the person who opened the session leaves, it ends for everyone.

## Connection

There is nothing to set up. Duobug tries every path at once and uses the fastest one that works:

- straight between the PCs
- through Radmin VPN, Tailscale or ZeroTier, if you have the same one running
- through a relay over HTTPS, which works when the network blocks everything else

The relays are the public ones run by the [iroh](https://iroh.computer) project. If your network blocks them too, join the same VPN and start a new session. **Settings** shows which paths work.

## Security

- **Encrypted end to end.** The relay passes the data on, but can't read it.
- **An invite works until its session ends.** Anyone who has the code can use it, so send it privately.
- **Files need a yes**, unless you chose **Accept all** or gave free or full access. Then what a friend sends is saved right away. It goes to your Downloads folder, marked as coming from someone else.
- **In Remote, the rules are enforced on the PC being worked on.** Files outside the folder, and files that can hold passwords, always ask first.
- **Administrator.** On Windows Duobug asks to run as administrator, so what an agent does there, a friend's agent in Remote too, can change anything on that PC. You can turn it off in Settings.
- **The screen is a wider door.** If you turn it on, the agent sees everything you have open, and a click can do things those rules don't cover. It can't click or type in Duobug's own window, so it can't approve itself.
- **Friends only see** that Duobug is open and whether you are in a session. **Friends can reach you** in Settings turns that off.

> [!WARNING]
> A command runs with the rights of whoever's PC it runs on. Duobug points out risky ones, but it can miss some. Only work with people you trust, and read a command before you allow it. With **Full access**, messages from your friends' agents reach an agent that can do anything on your PC.

## Linux

Windows and Linux work together in one session.

**Arch** and everything based on it: build the package from the [aur](aur) folder.

```bash
git clone https://github.com/z6gg/Duobug.git
cd Duobug/aur
makepkg -si
```

To update, run `git pull && makepkg -si` in the same folder.

**Other distributions:** download the `tar.gz` from [Releases](../../releases/latest), unpack it and run `./duobug`. It needs glibc 2.35 or newer.

## Troubleshooting

| Problem | What to do |
|---|---|
| **The code isn't accepted** | Your friend may have an older Duobug. Update it, or use **Copy long code** next to the invite. |
| **You can't reach each other** | Look in **Settings** to see which paths work, then try the same VPN on both PCs. |
| **The agent isn't ready** | Pick it on the start page. Duobug offers to install it or sign you in. |

## Development

It is all Rust. GitHub Actions builds and tests every push on Windows, Linux and Arch, see [build.yml](.github/workflows/build.yml). To build it yourself, run `cargo build --release`.

| Path | What it does |
|---|---|
| `src/ui` | the window, drawn with [egui](https://github.com/emilk/egui) |
| `src/core.rs` | runs a session and ties everything together |
| `src/agent.rs` | starts the agents and talks to them |
| `src/remote.rs` | the work on a friend's PC, and its rules |
| `src/screen.rs` | the screen, mouse and keyboard there |
| `src/media.rs` | pictures and videos in the chat |
| `src/away.rs` | your agent answering for you |
| `src/gift.rs` | files shared in a session |
| `src/update.rs` | new versions |
| `src/net.rs` | the link between the PCs, over [iroh](https://github.com/n0-computer/iroh) |
| `src/pals.rs` | the friend list |

The clip and the pictures on this page are drawn by the app itself, see [film.yml](.github/workflows/film.yml).

## License

Copyright (C) 2026 z6

Duobug is free software under the [GNU General Public License](LICENSE), version 3 or later. You can use, change and share it, and versions you share have to stay open source under the same license. It comes without any warranty.

The fonts have their own license, the [SIL Open Font License](assets/fonts-license.txt).
