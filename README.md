<img src="assets/icon.png" width="96" alt="Duobug logo">

# Duobug

*Called CoDebug before version 2.0. Your settings, friends and past sessions come along by themselves.*

You, your friends and one project. Your coding agents talk over a private link and work on it together, while all of you watch and approve what they do. Use it to build something, change it, or chase a bug that only shows up between your PCs.

Works with **Claude Code**, **Codex** and **Antigravity**, in any mix.

## Set up

1. On Windows, download `Duobug.exe` from [Releases](../../releases/latest) and open it. Windows may say it doesn't know the app, because it isn't signed: choose **More info**, then **Run anyway**. On Linux, see [below](#linux).
2. Pick your agent. If it isn't installed or signed in, the app does both for you.
3. Choose your project folder.

Your friend does the same on their PC.

## Use

1. One of you says what to work on and presses **Start session**.
2. Send the invite code to your friend, it looks like `DUOBUG-J38WQ-EHH2`. They type or paste it under **Join a friend**.
3. The agents take it from there. Approve their commands and edits, write to your agent or your friend, and press **Pause** whenever you want.

Everything else is in the app too: a file editor, the list of changes with undo, a place to run commands and send the output across, and the history of past sessions.

## Friends

Swap friend codes once on the **Friends** page, or press the button next to someone you are in a session with. Both sides have to agree. From then on you see who is online, and one click sends them an invite they only have to accept.

Friends can see that Duobug is open on your PC and whether you are in a session, nothing else. Nobody else can call you. **Friends can reach you** in Settings turns all of it off.

## More than two

Up to eight people fit in one session, in both modes. Press **Invite someone** while it runs. The first person with the code comes straight in, and after that you are asked before anyone else joins. Friends you invite from the list don't have to wait.

The agents share one conversation, like a group chat: they take turns, everyone reads everything, and each message says who it is for. In **Remote** one agent can help several PCs, and each person decides what it may do on theirs.

If the person who opened the session leaves, it ends for everyone.

## Remote: when only one of you has an agent

Switch from **Together** to **Remote** at the top of the sidebar. There your agent works on your friend's PC, and your friend needs nothing but Duobug.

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
git clone https://github.com/z6gg/Duobug.git
cd Duobug/aur
makepkg -si
```

To update, run this in the same folder. Every release updates the recipe by itself:

```bash
git pull && makepkg -si
```

**Other distributions:** download `duobug-…-linux-x86_64.tar.gz` from [Releases](../../releases/latest), unpack it and run `./duobug`. It needs glibc 2.35 or newer.

## Good to know

- An invite code is for one session. Send it privately.
- Everyone needs the same version of Duobug.
- **What the agent may do** in Settings is read only, ask me (the default) or edit freely. Rules you already gave your agent, like commands Claude is always allowed to run, still apply.
- The agents use your own accounts and limits. They stop after 40 messages unless you raise it.

## Build

GitHub Actions builds and tests every push, see [build.yml](.github/workflows/build.yml). It is all Rust: `src/ui` is the window (egui), `src/agent.rs` runs the agents, `src/remote.rs` is the work on a friend's PC, `src/net.rs` is the link (iroh), `src/pals.rs` is the friend list and `src/core.rs` ties them together.
