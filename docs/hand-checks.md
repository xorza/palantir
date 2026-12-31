# Hand checks

What no test can check: the steps, and what must be seen.

## Sign out, on Windows and GNOME

Really sign out, with an app that sleeps 2 s and 500 ms in its `Drop` and then writes a file: the file
is there. Played by a script, the messages of a Windows sign out and the portal's end of a session
leave it there.

## An input method

On the showcase's Text input page, in the field under "An input method". On macOS: add the Japanese
Romaji input source, switch to it, type `nihon`, then Space to pick a candidate and Enter to commit.

- The text in the making shows underlined at the caret.
- The candidate window opens beside the caret and follows it.
- "The app has" stays the same until the text is committed.
- Enter commits the text only, and a second Enter submits the field.
- Escape while composing cancels the text and keeps the focus.
- With an input method on in its Latin mode, typing `abc` shows `abc`, once.

## Closing a window with changes

On the showcase's App & windows page, by the window's own close button.

- With "There are changes to lose" off, the window closes.
- With it on, the window stays and asks. Stay keeps it open, and Close closes it.
