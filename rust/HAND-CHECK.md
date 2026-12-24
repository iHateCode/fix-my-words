# Checking the app by hand

The automatic tests cannot see a real window, a real app, or a real paste. Go through this page after a change
to the app, and after an update of macOS. Steps 1 to 9 take about half an hour. Step 10 is read a day later.

You need: the app running with a saved key, Slack or Teams, Word, Outlook and Chrome. Each fix is a paid request
to the AI service, so use short made-up text, such as "teh cat sat on teh mat". Do not use real mail or messages,
and send nothing.

If a step does not do what it says, write down the step number, what you saw, and the version from the menu bar
icon, About.

1. **Version.** Menu bar icon, About. You see a version such as "0.1.0+1a2b3c4". The part after "+" names the build.

2. **Real apps.** In Slack or Teams (a message you do not send), Word, a new mail in Outlook, and a text box on a
   web page in Chrome: select your made-up text, press ⇧⌘W, pick Proofread, press Replace. Each time the new text
   takes the place of the old one, and nothing else changes. Then copy a word before one of these fixes and paste
   after it: you get your word back.

3. **Clicked away.** Do a fix, and before you press Replace click somewhere else in the same document. The text
   must not land in the wrong place. If nothing is pasted, the panel says why and offers Copy. Do the same in Slack
   or Teams, but open another conversation before you press Replace: nothing is pasted there. After a refusal,
   click in another app and press the shortcut of a single command, if you gave one a shortcut (step 6): the
   panel with the result comes forward, and only a second press starts a new fix.

4. **Spotlight during a paste.** In Settings, Commands, switch on "Apply instantly" for Shorter. Select text, use
   Shorter, and at once press ⌘Space to open Spotlight. Nothing may be typed into Spotlight. Press Esc, and see
   whether your text was changed or the panel says why not. Switch "Apply instantly" off again.

5. **Dragging.** Do a fix. While the text is still arriving, drag the panel by its top, onto a second screen if you
   have one. It follows the mouse and stays there. Click the ✕: one click closes it.

6. **Your own shortcuts.** In Settings, give Shorter a shortcut in the "Hotkey:" box and use it: no list opens.
   Change the main shortcut in General, quit the app, start it again, and use the new one. Try to give Rewrite the
   same shortcut as Shorter: you are told that Shorter already uses it.

7. **Recording and Pause.** Click a shortcut box and press ⌘W, then click it again and press ⌘Q: the window does
   not close and the app does not quit. Put your shortcuts back to what you want. Then tick Pause in the menu: the
   main shortcut now reaches the app in front. Untick it: the list opens again.

8. **A large picture on the clipboard.** In an image app, copy a very large picture (over 50 MB). Do a fix in
   Word. The app says that your clipboard could not be saved, either at once (nothing is copied, and it asks you to
   copy something small) or when you press Replace (nothing is pasted). Copy a word and try again: it works. Skip
   this step if you have no picture that large.

9. **VoiceOver.** Press ⌘F5 to switch VoiceOver on, and do one fix. It reads "Changes" with the removed and added
   words, and names each button. Press ⌘F5 to switch it off.

10. **Memory after a day.** After a day of normal use, open Activity Monitor, tab Memory, and write down the figure
    for "Fix My Words POC" while the app is doing nothing. Above 40 MB is worth reporting.
