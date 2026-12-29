# Playing online

Two or three people play together, each at home. A small server brings them together by a code, and
passes their packets on where no straight way between two of them is found.

## The game

1. All need the same version of this program and the same game files. The game checks.
2. On the page "Play online" choose "Server" and type where the server is, such as
   `play.example.com` or `203.0.113.5:7777`. It is remembered. `--server NAME` does the same
   for one time only.
3. One chooses "Host new game" or "Host saved game" and tells the others the five letters.
   They are also written to the console, to be copied from there. For a new game he says first
   whether there are two characters or three.
4. The others choose "Join game" and type them.
5. It begins as soon as everybody is there. With three characters the host can press fire to begin
   with one friend; the computer plays the third.

The host is player 1 and keeps the saves. Anybody can pause and go on. When someone leaves or is
cut off (after eight seconds), the computer takes over his character, and if two are left they
go on together, even without the host; but then the game is not saved any more. Nobody can come
back into a game that goes on: host again from the save. Dragging the window on Windows holds the
game up for everybody, and after eight seconds the others go on without that one.

**Two at one machine.** The second player joins on the "Play online" page with Start on his own
controller; for the keyboard, choose "One player local" there. That works for the host and for a
guest, and is always a game with three characters: the pair and one friend. In the game his own
Start (or Enter) gives his character to the computer and takes it back, as in a game at one machine,
and so does pulling out his controller. "Main menu" ends it for both of the pair, and the friend
plays on. If the friend goes, the pair plays on. If more people come than there are characters, a
pair plays with one of them.

## The server

    cargo build --release -p ce-server
    target/release/ce-server --port 7777

It needs one UDP port, 7777 unless told otherwise, and very little else: a game that is passed on
takes about 15 KB a second each way for each pair. It keeps nothing on disk and does not write down who plays.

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

Only what is pressed goes over the network. All machines play the same run (`ce_sim::Run`) from
the same start. Each answers its own player after one to three ticks and guesses that the others
go on as they did; where that was wrong it goes back up to eight ticks and plays them again (GGRS).
Every half second they compare a checksum of everything.

Packets (`ce-net`) begin with `CE`, a version and a kind. Questions to the server are 64 bytes and
its answers shorter, so that it cannot be used against others. Before it opens or joins
a game for anybody, he has to send back a cookie: that shows that the address is his. New games and
codes tried are limited to thirty a minute for each address. A player is known to the server by a
random token, and to each other player by a secret that the server gives those two. There is no encryption:
only presses are sent. They learn each other's addresses.

Greetings go out on every way four times a second: to the address in the local network, to the one
seen from outside, and through the server. The first that works in both directions is used.

The host tells the guests what will be played, with a number; they answer to that number. Once all
have agreed to begin, the host closes the room: from then on nobody can join, and it lasts as long
as anybody is in it.

A guest's answer also says whether two people sit there. The host then decides which character
belongs to which machine, so that player and machine are not always the same number: the host's
people come first. One of two who has gone keeps his place in what is sent, and can come back; for
the server a pair is one machine like any other.

**When one of three goes.** GGRS cannot take a player out at a moment that both others agree on, so
this is done around it (`session.rs`, `handover.rs`). Whoever has lost somebody stops and says to
the others: who stays, up to which tick he has everybody's presses, and the last forty ticks of
them. Whoever hears that stops, too, and says the same for himself. Once those who stay agree on
who that is, all go to the latest of these ticks, with the presses that they lacked, give the
character to the computer and begin a new GGRS session from there. Packets of the game carry the
number of such changes, so that old ones do no harm. Who is not among those who stay goes on alone,
or is out if he chose to leave. One who wakes later and still plays the old game is told it again.
If two do not hear each other but both hear the third, he goes on with the one who said so first.
