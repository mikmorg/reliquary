# What simulated relatives made of it

2027-01-01. People made of software lived for 10 to 30 days with the real server, engine, invitation page and window, seeing only what is on the screen and doing only what hands can do. The desktop around them, the download, Windows' blue box and the Microsoft Store were imitations, and the clock jumped from day to day.

- **A crowd** (`app/sim/crowd.mjs`): scripted habits. They skim, overlook, lose patience, take fright and come back later. 24 of them for 10 days (before the fault below was mended, and with the window's own stopwatch not yet following the jumps in time).
- **Five readers** (`app/sim/live.mjs`, characters in `app/sim/people.mjs`): a language model playing one person each, told nothing about the program, questioned at the end. What they said was compared with what the server really held.

## How far this can be trusted

It shows what *can* go wrong, not how often it will. The habits of the crowd are guesses. The readers are more patient and read better than people do. Nobody signed in to Apple, waited for a real upload or saw a real warning. Two or three real relatives, watched in silence, would be worth more than all of it.

## Found and put right

**The iPhone photos were never offered to someone who began with the phone.** Whoever pressed "Set this up" on the very first list, before adding a folder, was told "the app offers them to you once they are here". The app did not count this as a start, so it never looked, and greeted them as new the next time. The same held for a copy from Google Photos. Mended, with a test.

## What held

- No file of anybody's was changed or removed by the app.
- Nothing went before a yes, and what was held back stayed back (Aisha's private photos, and a letter from her therapist in a folder she had not added).
- Everybody who wanted something back got it, in the crowd and among the readers who tried.
- All 24 of the crowd got in, some after being frightened off once by the blue box. 21 said yes to sending.
- The report of a few new photos, with small pictures and one large button, was liked by every reader who met it.

## What went wrong in the design

In order of harm. The owner agreed to changing 1 to 4, which was done on 2027-01-01; what follows describes the app as it was before. 5 to 7 are open.

1. **Private things go to the whole family unnoticed.** Derek and Paul added Pictures with the large buttons. It was set to "The whole family" beforehand, and the folder "Private" inside it went along. The screen gave a number, not names; the names were one press further ("Show the folders inside"). `passwords.txt` went to the organiser the same way, and was first named after it had gone. Of the 21 in the crowd who said yes, the 15 who had such things all sent them. (That figure says only that nothing in the app stops it: the crowd cannot untick.) *Now:* the report names the folders inside, and the yes is followed by a question about names that suggest something private. What is for the whole family is also looked over by the organiser first.
2. **Nothing says that the archive is a second copy.** Paul deleted photos to make room, and was encouraged by "Deleting a file on your computer never removes it from the archive" and "If you deleted them on purpose, there is nothing to do". The brief calls the archive a second copy. Once the first is gone, it is the only one. *Now:* said at the welcome, on the main screen, in Help and wherever something has gone missing.
3. **"Everything is safe" is heard as "all I have".** Four of the five took it, or could take it, to cover the phone, or papers that had been left out. The line below says "from your folders", and is not read. *Now:* "Everything you added is safe", with what is not in it below.
4. **The number goes down after deleting.** The main screen counts what is still on the computer ("383 items … in the family archive") and "Get something back" counts what the archive holds (413). Margaret and Paul both concluded that the archive had lost something. *Now:* what was deleted still counts, with a note that it is no longer on this computer.
5. **"The whole family" can not see anything yet.** Margaret and Rosa believed for days that the family was looking at their photos. Only Help says otherwise.
6. **That the organiser can see everything comes after installing.** Aisha would have wanted to know it from the invitation.
7. **The link in the message is a dead end afterwards.** Whoever presses it again to open the app reads "This invitation cannot be used", and nothing about the app they already have. (25 times in the crowd; too many, as their message never leaves the desktop.)

## After the changes

The crowd of 24 again, 10 days, the same seed: 20 said yes. 4 of them sent something they did not want to (before: all 15 who had such things), each by pressing "Add this too" below its name; 13 had pressed "Leave these out" at least once. Everyone who looked for a lost thing got it back, and no file was changed. The crowd presses "Leave these out" because it is the large button; whether real people read the names, it cannot tell.

On the way, a fault in the crowd itself was mended: people who opened a single document never turned back from it, and so never came to their yes. The two runs are therefore not exactly alike.

## Running it again

```bash
sudo apt-get install faketime
cargo build
node app/sim/crowd.mjs 4 8              # about a minute; people, days, seed
SIM_LOG=/tmp/crowd.json node app/sim/crowd.mjs 24 10 7    # the run above; about four minutes
node app/sim/live.mjs begin paul 18600  # then, in another terminal:
node app/sim/live.mjs do 18600 look     # press 3, type 4 words, down, up, close, wait 5; truth and end are for whoever runs it
```
