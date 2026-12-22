<img src="assets/icon.png" width="96" alt="CoDebug logo">

# CoDebug

Two people, two PCs, one project. Your coding agent and your friend's agent talk over a private link and work on it together, while you both watch and approve what they do. Use it to build something, change it, or chase a bug that only shows up between your PCs.

Works with **Claude Code**, **Codex** and **Antigravity**, in any mix.

## Set up

1. On Windows, download `CoDebug.exe` from [Releases](../../releases/latest) and open it. Windows may say it doesn't know the app, because it isn't signed: choose **More info**, then **Run anyway**. On Linux, see [below](#linux).
2. Pick your agent. If it isn't installed or signed in, the app does both for you.
3. Choose your project folder.

Your friend does the same on their PC.

## Use

1. One of you says what to work on and presses **Start session**.
2. Send the invite code to your friend. They paste it under **Join a friend**.
3. The agents take it from there. Approve their commands and edits, write to your agent or your friend, and press **Pause** whenever you want.

Everything else is in the app too: a file editor, the list of changes with undo, a place to run commands and send the output across, and the history of past sessions.

## Remote: when only one of you has an agent

Switch from **Together** to **Remote** at the top of the sidebar. There your agent works on your friend's PC, and your friend needs nothing but CoDebug.

1. Say what your agent should do there and press **Create invite**.
2. Your friend pastes the code, picks a folder and chooses what your agent may do: **look only**, **ask me each time** or **free access**.
3. Both of you see every step with its reason and its result. Your friend can hold or stop it at any time, and undo changes to files on the **Changes** page.

You decide whether your agent asks you first too, and whether your friend can give it tasks: not at all, through you, or directly.

It can read, search, write and edit files, run commands and ask your friend questions. It is not a remote desktop or a server: nothing stays installed, no port is opened, and it ends with the session. The rules are enforced on your friend's PC. Files outside the folder and files that can hold passwords always ask first.

A command still runs with your friend's rights, and spotting risky ones is a second look, not a guarantee. Only let someone in you trust, and read before you say yes.

## Connecting, also from Egypt

There is nothing to set up. The app tries every path at once and uses the fastest one that works:

- straight between the two PCs
- through Radmin VPN, Tailscale or ZeroTier, if you both have the same one running
- through a relay over HTTPS, which works when the network blocks everything else

The link is encrypted end to end, so the relay can't read it. The relays are the public ones run by the [iroh](https://iroh.computer) project. If they can't be reached from your network, join the same Radmin VPN or Tailscale network and start a new session. **Settings** shows which paths work.

## Linux

Windows and Linux work together in one session.

**Arch** and everything based on it. The package is not on the AUR yet, so build it from the [aur](aur) folder:

```bash
git clone https://github.com/z6gg/CoDebug.git
cd CoDebug/aur
makepkg -si
```

To update, run this in the same folder. Every release updates the recipe by itself:

```bash
git pull && makepkg -si
```

**Other distributions:** download `codebug-…-linux-x86_64.tar.gz` from [Releases](../../releases/latest), unpack it and run `./codebug`. It needs glibc 2.35 or newer.

## Good to know

- An invite code lets one person in, for one session. Send it privately.
- You both need the same version of CoDebug.
- **What the agent may do** in Settings is read only, ask me (the default) or edit freely. Rules you already gave your agent, like commands Claude is always allowed to run, still apply.
- The agents use your own accounts and limits. They stop after 40 messages unless you raise it.

## Build

GitHub Actions builds and tests every push, see [build.yml](.github/workflows/build.yml). It is all Rust: `src/ui` is the window (egui), `src/agent.rs` runs the agents, `src/remote.rs` is the work on a friend's PC, `src/net.rs` is the link (iroh) and `src/core.rs` ties them together.
