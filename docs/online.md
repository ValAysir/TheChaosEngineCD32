# Playing online

Two people play together, each at home. A small server brings them together by a code, and
passes their packets on where no straight way between them is found.

## The game

1. Both need the same version of this program and the same game files. The game checks.
2. On the page "Play online" choose "Server" and type where the server is, such as
   `play.example.com` or `203.0.113.5:7777`. It is remembered. `--server NAME` does the same
   for one time only.
3. One chooses "Host new game" or "Host saved game" and tells the other the five letters.
   They are also written to the console, to be copied from there.
4. The other chooses "Join game" and types them.

The host is player 1 and keeps the saves. Either can pause and go on. When someone leaves or is
cut off (after eight seconds), the computer takes over his character; host again from the save
to go on together. Dragging the window on Windows holds the game up for both.

## The server

    cargo build --release -p ce-server
    target/release/ce-server --port 7777

It needs one UDP port, 7777 unless told otherwise, and very little else: a game that is passed on
takes about 15 KB a second each way. It keeps nothing on disk and does not write down who plays.

**On a rented Linux machine.** Copy `ce-server` to `/usr/local/bin`, open UDP port 7777 in its
firewall (and in the provider's, if there is one), and let systemd run it with this in
`/etc/systemd/system/ce-server.service`:

    [Unit]
    Description=Chaos Engine matchmaking
    After=network-online.target
    Wants=network-online.target

    [Service]
    ExecStart=/usr/local/bin/ce-server --port 7777
    DynamicUser=yes
    Restart=always

    [Install]
    WantedBy=multi-user.target

Then `sudo systemctl enable --now ce-server`.

**On your own PC.** Run `target\release\ce-server.exe` and allow it through the Windows firewall.
In your router forward UDP port 7777 to this PC. Your friend's server is your public address; yours
is `127.0.0.1`. It is there only while it runs.

**In one house.** As on your own PC, but without the router: the other one's server is the address
of the PC in your network, such as `192.168.1.20`.

## How it works

Only what is pressed goes over the network. Both machines play the same run (`ce_sim::Run`) from
the same start. Each answers its own player after one to three ticks and guesses that the other
goes on as he did; where that was wrong it goes back up to eight ticks and plays them again (GGRS).
Every half second both compare a checksum of everything.

Packets (`ce-net`) begin with `CE`, a version and a kind. Questions to the server are 64 bytes and
its answers shorter, so that it cannot be used against others. Before it opens or joins
a game for anybody, he has to send back a cookie: that shows that the address is his. New games and
codes tried are limited to thirty a minute for each address. A player is known to the server by a
random token and to the other player by a secret that the server gives both. There is no encryption:
only presses are sent. The two learn each other's addresses.

Greetings go out on every way four times a second: to the address in the local network, to the one
seen from outside, and through the server. The first that works in both directions is used.
