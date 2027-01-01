# Changelog

Every GBurn release, newest first. Downloads are on the [releases page](https://github.com/gworkshopapps/gburn/releases).

## 0.4.63

**In short:** An important update for everybody who moves the head from GBurn, and for fiber lasers with more than one lens.

**Moving the head**
- **Go to, spots and "To origin" end at the same place however often you press them.** A double click, or a press while the head still moved, sent it too far, up to twice the way.
- **Ruida: a small jog after moving the head with the laser's own keys starts where the head is.** It raced back to where GBurn had last sent it.
- K40: after a Stop, Frame asks for Home first.
- Another saved machine no longer starts at the last one's user origin, and "Set origin" waits until the laser has said where its head is.

**Fiber lasers**
- **Every saved machine has its own lens correction file.** A second lens was burnt with the first one's file, at the wrong size. If you have more than one lens, pick the right file once for each machine (Machine Settings › Galvo), then Connect.

**In the browser**
- If GBurn ever crashes during a job, it still tells the laser to stop, and asks you to check it.

**Numbered and named tags**
- **The next sheet goes on with the next number, and with the next name in your list.** A sheet of twelve burnt 1 to 12, and the one after it 2 to 13. "After … start again from" counts within a sheet too.

We checked this with simulated lasers, not on real ones.

## 0.4.62

**In short:** Fixes sizes and fills that came out wrong, and keeps your work and your numbers through undo, export and saving.

**What burns**
- **Offset fills, and fills with an inset or edge loops, are right now where outlines overlap or cross.** A shape could stay without its fill, or its lines were burnt twice.
- **SVG shapes with a unit of their own (width="50mm") come in at that size.** They came in at about a quarter of it.
- Tabs keep the cut direction and get the lead-in too.
- "Start the Cut Here" works on a side, not only at a corner.
- G-code lasers with a rotary: the surface now moves at the layer's speed. It ran faster or slower when a turn of the motor isn't as long as the object is round.
- "Finish each part" keeps a shape's fill and outline together when it has a power of its own.
- Smoothieware and RepRapFirmware: dots and "cut through" are written as tiny moves now, because these lasers don't fire standing still.
- Fiber lasers: shapes right at the edge of the lens field are no longer left out.

**Your work**
- **Undo leaves the unit, the bed, your notes and the layer you're on as they are.**
- **An export you cancel no longer uses up a serial number or a row of your data file.** The same goes for a Start you cancel.
- Save stops and tells you when the file was changed somewhere else since you opened it.
- Virtual arrays stay through Weld, Bridges, Split and Trim, and move as a whole with Center and Print & Cut.
- Edit Text keeps a text on its path. A code you bent or a letter you changed by hand stays that way at Start.
- LightBurn material libraries: Fill + Line, Offset and picture entries come in as what they are, and your own settings stay.
- Nesting keeps clear of locked shapes, wherever they are on the bed.
- Round Corners keeps both parts of a shape with a narrow neck.
- Panning with the middle button no longer drops the line you're drawing.

**Laser**
- After a Stop, GBurn gives the laser 3 seconds to confirm it instead of 1.5. A laser that takes a moment to restart no longer sets off the warning.
- In the browser over USB, a Stop goes out at once, whatever the browser is still busy with.
- Marlin: a job started right after a frame, or right after connecting, no longer stays on "Running" for ever.
- GRBL: after a refused line, Start waits until the laser has worked off what it still had.
- BlazeX M3 and M3 Pro are in "Choose your machine".

We checked this with simulated lasers, not on real ones.

## 0.4.61

**In short:** Safer Stop, Pause and Resume, and the Material Test in your own speed unit.

**Laser**
- **GRBL: if the laser refuses a line while you press Pause, the job now stops and says so.** Before, Resume could skip part of the job with the beam on.
- **Fiber lasers (EZCAD2): Stop after a USB fault now sends everything that switches the laser off,** the source included, even when the laser answers late. If GBurn can't confirm the Stop, it still says so: then use the E-stop or the key.
- **Ruida over the network:** a packet that couldn't be sent is sent again. If the laser stops answering while a job is being sent, GBurn sends it a Stop. A Pause that never arrived no longer shows as "Paused".
- K40: GBurn says so when a Stop gets no answer.
- On GRBL and xTool lasers, a job started right after Home, a jog or Frame no longer shows "Done" too early.
- xTool: Frame is sent step by step, as a job is, and a laser that stays silent for a minute during a job is reported. The same goes for Marlin.
- Marlin lasers that answer with their buffer state no longer stand still after the first line.
- A GRBL laser that reports in inches ($13=1) shows its position right.
- "Keep framing until Stop" no longer starts the frame again by itself after a job.

**Tests on material**
- **The Material Test uses the speed unit from Machine Settings:** mm/s, mm/min, in/s or in/min, on the labels too.
- **The labels have settings of their own:** line or fill, speed, power and line interval. GBurn keeps them for the next test and warns when they are stronger than the current layer.
- With inches on, the cell size is read in inches.

**Your work**
- Auto-Group around several texts no longer loses one of them at Start.
- Delete Duplicates only deletes shapes that really lie on each other and burn alike. It could take one line of an X, or the cut line under an engraving.
- A material or machine saved by a newer GBurn no longer empties your list.
- Text with a serial number around a mirrored shape burns the way you see it.

We checked this with simulated lasers, not on real ones.

## 0.4.60

**In short:** Fixes wrong laser power after pasting and Offset Shapes. Text stays where you see it.

**Power**
- **Pasted shapes go back to the layer they were copied from,** also when two layers have the same name or color. Pasted into another design, they bring their own layer along unless one there burns exactly the same.
- **Offset Shapes keeps a shape's own power and cut priority.** With "all together" on, holes still shrink when the part grows.
- "Rest − first" in the Boolean Assistant gives the pieces the settings of the shape they came from, not of the shape that cut them.
- On a Fill + Line layer, a hole with its own power now has its outline burnt at that power.
- An entry in a LightBurn material library (.clb) that has a sub-layer comes in with its own power, speed and passes, not the sub-layer's.

**Place**
- Text inside a rectangle, or around a shape you turned and then reversed, stays where you see it at the next Start.
- With a rotary on the A axis and a user origin, the job starts at the chuck's own zero.

**Laser**
- After you change laser mode ($32) on a GRBL laser, GBurn asks the laser for its settings again and starts nothing until it has answered. Pause then goes by the new setting.

**Web app**
- Closing the tab while it still feeds a job asks first, and stops the laser if you close it anyway. A job the laser already has in full runs on. The Start card says when the beam could stay on after the tab is gone.

**LightBurn files**
- If you import several files, the box shows the layers of all of them, and it closes when you open another design.

We checked this with simulated lasers and compared job files with the last version: they differ only where these fixes apply.

## 0.4.59

**In short:** What burns is now what you see: the right power, in the right place, also for LightBurn files.

**LightBurn files and libraries**
- **Every cut setting in the file gets its own layer,** also when two have the same name or your design already has a layer called that. Before, a shape could burn with another layer's settings.
- **Settings LightBurn leaves out of the file now get LightBurn's own values:** air assist on, lowest power 20 %.
- **After opening, a box shows every layer:** its speed, power and air, and what GBurn could not take over.
- **A layer that would burn differently comes in switched off,** for example one with a sub-layer, a negative image or a Z offset. Check it, then press Switch on.
- LightBurn's tool layers T1 and T2 no longer burn, and a material library (.clb) comes in with the power of the first laser.

**Power**
- A layer you changed no longer jumps back to its material's settings when you save something in the Material Library.
- A shape with its own power keeps it after Split, Bridges, Union, Weld and Trim, and a hole with its own power stays a hole when the shape around it is filled.
- "Shared edges: cut once" no longer drops outlines made of very short pieces.
- Paste puts shapes on the layer they came from, also after you moved the layers.
- A material picked on a sub-layer's tab changes that sub-layer.

**Place**
- Text around a circle or another shape stays where you see it when you turn that shape.
- Choosing another machine from the list no longer keeps the last machine's mirrored corner, and it leaves your saved machine as it was.
- Frame goes round all copies of a virtual array, and the review card shows the size and start point of the real job.

**Files**
- Warp no longer lets corners cross. That could save a design that didn't open again.

**Window**
- The colors, the unit, Page and Snap in the status bar stay in place while you move the pointer.

We checked this with simulated lasers and by comparing job files with the last version, and with LightBurn's own laser files for two projects. Sub-layers, kerf, tabs, negative images, Z settings and power scale of a LightBurn file are named in the box, but not taken over yet.

## 0.4.58

**In short:** Please update. This version fixes faults that could leave the laser on or make it burn too strongly in rare cases.

- **GRBL: a new full power value ($30) counts right away.** After you changed $30 in the Console, with a macro or in GRBL Settings, GBurn could go on with the old value, and a job could burn far too strongly. Now it asks the laser first and starts nothing until it has answered.
- **GRBL: nothing gets in the way of a frame.** Jogging or typing a line while the laser framed with its beam on could lose the line that switches the beam off. GBurn now waits until the frame is done, or you press Stop.
- **K40: Stop and Pause are sent again when the board refuses them,** and GBurn tells you if they didn't get through. A lost Resume no longer turns the next Pause into a Resume.
- **Pause before / after a cut: the next layer starts at its own power.** On GRBL and Smoothieware, the run-up of an engraving after a cut with a pause could burn at the cut's power.
- **"Blank moves as G0" no longer burns the white gaps of a picture** in constant power without laser mode, or on a Snapmaker.
- **Desktop app: if GBurn itself crashes during a job, the laser still gets a Stop.**

**If you use one of those two settings, export your saved G-code files again:** files made with an older version still have the fault.

**Use Preview before Start** in two cases that the next version fixes: after you chose another machine from the list (the job can come out mirrored), and when you burn only the selected shapes of a virtual array (Frame shows one copy, all of them burn).

**After opening a LightBurn file or library, check every layer's speed, power and air in Cuts before Start.** Some settings can come in differently than LightBurn had them; the next version fixes that too.

Found in our own code review, not on a customer's laser. We tested the fixes with simulated lasers, not on a real GRBL laser or K40. Whatever the program does: never leave a running laser alone, and keep its own Stop or switch within reach.

## 0.4.57

**In short:** A Ruida laser on USB that doesn't connect now tells you what to do.

- **Ruida over USB: GBurn tries again when the laser's port is there but doesn't open yet,** for example right after you switch the laser on.
- **If it still can't connect, the message says what to check:** the laser, the cable, and other laser programs that may be open.
- American spelling in GBurn's English texts: color, center, gray, fiber.
- The user manual says at which size a picture comes in.

## 0.4.56

**In short:** Pictures come in at the size stored in their file.

- **A PNG, JPEG, BMP or WebP picture with a DPI in its file comes in at that size.** A picture of 600 × 300 pixels at 300 DPI is 50.8 × 25.4 mm. Before, every picture came in 100 mm wide. This goes for Draw › Picture, File › Open and Import, and files dropped on the window, on the desktop and in the browser.
- A picture without a DPI comes in 100 mm wide, as before. So does one with 72, 96 or 144 DPI: programs, cameras and screenshots write those when nobody chose a size.
- A picture larger than the bed is made smaller, and the message at the bottom tells you the size in its file.

- Large pictures keep more of their detail (up to 3000 pixels a side, before 2000), and the view shows the whole picture after it is added.
- A very long, narrow picture could close GBurn on some graphics cards. Fixed.

## 0.4.55

**In short:** The Mac icon has the same size as other apps in the Dock, and updates put up with a virus scanner.

- **Mac: GBurn's icon is no longer larger than the others in the Dock,** also while GBurn runs.
- **Updates wait when another program holds GBurn's files.** A virus scanner or a backup looking at the program at the wrong moment made the update give up without a word. It now waits up to 8 seconds, and if it still can't install, the box says why. Your version stays as it was.
- Windows: the helper program GBurn Link shows GBurn's icon.
- Choose Your Machine lists the Sculpfun G9 as not supported yet.

## 0.4.54

**In short:** In the browser, a copy saved under another name no longer changes the original in your account.

- **File › Download a Copy under a new name keeps your original safe (browser version).** The open design stayed linked to the original in your account, so your next changes were saved over it, under the new name. Now the copy is a design of its own, and the original stays as it was. Under the same name it is just a backup, and you keep working on the design in your account. The apps for Mac, Windows and Linux didn't have this fault.
- Nest by Shape over Pages: the progress bar no longer jumps back when a new page starts.

## 0.4.53

**In short:** Nest by Shape hooks copies of a part into each other, so far more of them fit on a sheet.

**Nesting (Arrange › Nest)**

- **Copies of the same part are hooked together in pairs,** one turned to fill the hollow of the other. Hooks, brackets, notes and L-shapes used to fit into each other only by chance. In our test with a pair of eighth notes, 40 fit where 29 did before.
- GBurn tries several layouts and keeps the one that places the most.
- Nest by Shape now comes first in the menu. Nest on the Bed packs by boxes, in rows, and says so when Nest by Shape would be tighter.

**Also fixed**

- The first line of an exported G-code file carries the name you saved the design under.

## 0.4.52

**In short:** Nest by Shape no longer freezes GBurn, nesting keeps holes in their parts, and cleaning up shapes no longer changes their layers.

**Nesting (Arrange › Nest)**

- **Nest by Shape and Nest by Shape over Pages no longer freeze the window.** With a few curved shapes they could take minutes, with nothing on screen. They are now much faster, show how far they are, and Cancel leaves your design as it was.
- **Holes, engraving and everything else inside a part stay with it,** also when they aren't grouped. Before, each hole was nested somewhere else as a part of its own.
- Parts that don't fit are placed to the right of the bed. They used to stay where they were, often under the nested ones.
- If no part fits, nothing moves and GBurn says so, with your bed size.
- Words and other groups of separate shapes are nested by their whole outline, so other parts no longer land on them.
- Two nearly identical parts can no longer end up on top of each other.

**What gets burnt**

- **Simplify, Weld, Join Open Paths, Close Paths and Offset Shapes keep every shape on its layer.** With shapes from several layers selected, everything ended up on one layer, so an engraving could be cut.

**Connecting a GRBL laser**

- **If a laser has never answered, GBurn says so,** with what to check: is it switched on, is it the right port, is the baud rate right. Start, Frame, Home and the arrows then send nothing. The browser version now says it by itself too.
- When a laser confirms a Stop late, GBurn tells you.

**Easier to use**

- Centre on the Bed and Move to the Bed's… show the design where it is now. It could disappear from view.
- In the browser, Import Material Library opens the file window.
- Help › Request a Change opens with its type filled in.
- "Designs in your account" says so when there is no connection.

## 0.4.51

**In short:** GBurn now keeps a safety copy while you work without a break, Stop always stays within reach, and what you check in "Review the job" is exactly what burns. Messages and hints now come in all 13 languages. Please update before the next job.

**While a job runs**

- **No file window opens while a job burns.** Open, Import and Export used to put one on screen, and until you closed it, GBurn's Stop did nothing.
- **Keys no longer change the drawing behind an open question.** With "Review the job" open, Delete and the arrow keys changed the design that was about to burn.
- **Space pauses a job but never resumes it.** Holding Space to move the view could switch a paused laser on again. To go on, press Resume.
- "Hold to move" goes straight. It moved diagonally.
- "Keep framing until Stop" doesn't start again by itself after the computer slept or the browser tab was hidden.
- A cancelled "Start here" is forgotten. The next Start burned only the rest of the design.
- After switching to or from an xTool M1, the job is always made for the laser you picked.
- Disconnecting or quitting says so if a galvo or K40 didn't confirm the Stop.
- Ruida: a job paused while it is being sent ends with a message if the network fails, instead of staying at "Running".

**What gets burnt**

- **A layer that is switched off stays off, with all its sub-layers.**
- **Frames and text you add after a photo burn.** They landed on the photo's layer, where outlines don't burn. GBurn also warns you above Start when something sits on a layer that can't burn it.
- A picture moved to a Line or Fill layer no longer burns its frame.
- A turned or cut-out photo on a Negative layer keeps its corners blank.
- A hole with its own power is still a hole: the kerf makes it smaller, and it is cut before its part.
- Text with a serial number that you moved off its path stays where you put it.
- A second LightBurn file keeps its own cut settings.
- In inches, the sizes suggested for tests, text, codes and arrays are still millimetres. The Focus Test suggested 3 inches instead of 3 mm.

**Your designs**

- **The safety copy is made every few seconds, also while you keep working.** Before, it waited for a pause of 3 seconds.
- In the browser, a safety copy is no longer lost after a second crash, and GBurn opens your last design from your account.
- A damaged file no longer cuts your open design off from its own file or account entry.
- Opening a picture starts a new design with it. Import still adds it.
- Materials and machines saved in two windows no longer overwrite each other.
- A design made with a newer GBurn isn't opened and overwritten by an older one.

**Easier to use**

- **Messages, warnings and hints now speak your language.** Until now most of them were in English only.
- Long messages are shown in full, and connection errors say what to try.
- **Esc closes windows and cancels again,** and Enter confirms in every name and text box.
- Typing replaces the suggested name or text.
- The pages in Machine Settings open with a click on their name.
- A right-click works on the shape under the pointer.
- Deleting a template, a material, a drawing in My art or a file on the controller asks first.
- "0,5" counts as a half in text boxes.
- Very sharp corners are drawn without long spikes.

## 0.4.50

**In short:** a job no longer stops when GBurn's window is covered or minimised, turned serial numbers and codes burn the way you placed them, and parts that touch stay separate when a kerf is set. Please update before the next job.

**While a job runs**

- **GBurn keeps feeding the laser when its window is covered or minimised.** Before, a long job could run out of data there. With constant power, the beam could then stay on in one spot.
- Opening GRBL Settings during a job no longer ends the job.
- In the browser, a frame with the beam on stops when you switch to another tab.
- GBurn tells you when a GRBL laser stops answering during a job, or when a Marlin board has halted.
- Galvo: if the set-up didn't finish, Start and Frame are refused, and a slow moment on the computer no longer leaves out part of a job.
- If a Stop or Pause didn't reach a K40 or an xTool M1, GBurn says so.

**What gets burnt**

- **Text with a serial number, date or name, and QR codes and barcodes, stay turned, mirrored and sized as you placed them.** Before, each Start set them upright again at their first size. Copies in an array keep their direction too.
- **Parts that touch, or lie closer together than the kerf, stay separate.** Before, they became one part and the cut between them was missing.
- **With a cut priority or "finish each group", a hole stays a hole:** the kerf makes it smaller, it is cut before its part, and it isn't filled.
- An empty cell in a data file no longer burns the last row's code. After the last row, Start is refused; before, the tag itself was engraved.
- Data files saved by Excel as "CSV UTF-8" fill their first column.
- Text in one of your computer's fonts keeps that font after a restart. If the font is missing, the review card says so.
- A camera picture or background photo no longer moves the point where the job starts.
- "Burn only the selected shapes" with nothing selected no longer burns everything.
- A turned rectangle with round corners keeps its shape when you move it.
- Start here uses the same line direction as the job it continues.
- RepRapFirmware: the machine's zero is put back after a job that started from the current position.
- LightBurn export: cuts keep their full power at corners.

**Your designs**

- Work brought back after a crash still belongs to its design in your account. Before, saving it made a second one.
- GBurn starts with the design from your account that was open last. Before, it could open an old file of it.
- Two GBurn windows no longer share one safety copy.
- A design that makes GBurn close isn't opened again at the next start.
- You can drop a .gburn file on the window to open it.
- Starting without a network no longer leaves you signed out until a restart.
- The boxes for place and size work on a level or upright line.
- Large pictures need much less memory.
- Linux: if the computer has no file box, GBurn says what to install.

## 0.4.49

**In short:** GBurn no longer saves over a design that you changed on another computer, and updates now finish on slow connections.

**One design, two computers**

- **A design from your account that was saved somewhere else in the meantime is no longer overwritten without a question.** GBurn asks: keep both (yours is saved as a copy beside it), use the other one, or replace it. If you replace it, your account keeps the other version. The automatic save never decides this for you.
- If the design was deleted on another computer, GBurn says so and offers to save it again.
- A Quit that is waiting for a save also waits for your answer.
- On a slow connection, a save that took longer than two minutes could be sent twice. GBurn now waits for the answer.
- If a design from your account can't be opened, GBurn says why. Before, nothing happened.

**Updates**

- **A slow connection no longer ends an update.** The download carries on where it stopped if the connection drops, and it has a Cancel button.

**In the browser**

- **The safety copy of unsaved work now survives a browser crash, even for large designs.** Before, a copy made just before the crash could be lost, and a very large design got none.

**Other changes**

- Windows: the uninstaller is signed too.

## 0.4.48

**In short:** a Stop is sent at once, GBurn warns you when it can't confirm that the laser stopped, and a job no longer goes on by itself after the computer slept.

It was tested with simulated lasers and a simulated sleep, not yet on real machines, so please make a small test first.

**Stop and Disconnect**

- **Disconnect during a job now stops the laser first** and waits for a sign that the Stop arrived. Before, a Marlin laser could finish the moves it already held, and a Ruida on the network got a single Stop message that could be lost.
- **If the laser gives no sign that it stopped, GBurn says so**: "Couldn't confirm the Stop: check that the laser has stopped." This works for the Stop button too, and when you quit during a job. It covers GRBL, Marlin, Ruida and xTool S1 lasers. An xTool F1 can't confirm a Stop, so with an F1 you see the message whenever you disconnect during a job.
- **A Stop no longer waits behind lines that haven't been sent yet** on GRBL lasers. On Mac and Linux, a USB port that took no more data could hold the Stop back completely.
- **Stop stays on top.** An open window could cover the Stop button, and a pop-up question blocked it. While the laser works, Stop now shows over everything.

**When the computer sleeps during a job**

- **The job no longer goes on by itself when the computer wakes up.** GBurn tells the laser to pause or switch its beam off, sends nothing more of the job, asks you to check the laser, and waits for Resume or Stop. The desktop app already keeps the computer awake during a job, but closing a laptop's lid can still put it to sleep. A controller that already has the whole job, such as a Ruida after the upload, runs it without the computer: then only the laser's own stop button (or its lid switch, if it has one) stops it.
- In the browser, a job that is still being sent to a Ruida now pauses when you switch to another tab, as GRBL jobs already did.

**Connecting over USB in the browser**

- After a try as "Ruida over USB" that got no answer, connecting as GRBL could fail with "The port is already open". GBurn now lets go of the port properly.
- If a Ruida over USB doesn't answer, GBurn asks whether it really is one and suggests GRBL. The desktop app does this too.
- After a Ruida connection that failed or was cancelled, the next GRBL connection was treated as a Ruida. Fixed.

## 0.4.47

**Please update.** A full safety review of GBurn found several faults in how it stops, starts and places jobs. All of them are fixed here, each with a test that failed before the fix. They were tested with simulated lasers, not yet on real machines, so please make a small test first.

**Stopping**

- **A GRBL laser that restarts in the middle of a job gets no more of that job.** After an emergency stop, a reset or a dip in its power, a GRBL laser whose USB stayed connected could start moving again with the rest of the job. An alarm now ends the job too; before, GBurn went on showing it as running.
- **Stop and Pause act at once on a Ruida laser over USB in the browser.** Before, they waited until the whole job had been sent. Quick presses of Resume and Pause now reach a Ruida in the order you made them.
- **Fibre, CO2 and UV galvos**: if the board stops answering while a job starts or pauses, GBurn no longer leaves the laser armed: it sends the beam-off commands and reports the job as failed.

**Starting in the right place**

- **Frame shows where the job will really burn.** With Start from set to Current position or User origin, Frame traced the place where the design sits on the canvas. From the current position it also left the head at the wrong spot, so the job then burned there. Now it traces the right place and goes back to where the head stood. A rotary's scale counts as well.
- **Start here carries on in the right place** after a stopped job that began at the current position, and at the cut the laser had reached. If the stopped job had lowered Z, Z goes back first.
- **User origin**: with none set, Start now says so instead of burning at 0,0. With a rotary, the job lands on the origin.
- **The checks before a job** (bed size, checklist, review card) can no longer be skipped by a Start that failed because the cable was out.
- **Choosing another machine** no longer keeps the last one's full-power value, which could make everything burn too strongly. GBurn also warns when a live power override is still on.

**Cuts and dots**

- **Dots, and burning through at the start of a cut, now fire on GRBL lasers in laser mode (`$32=1`).** Before, they left no mark. If you use them, test the power again.
- 3D slices of a light picture burn, long dots on a galvo keep their full time, and dots on a K40 with pulse power use their own layer's power.
- Ruida over the network: a slow answer no longer makes GBurn send part of a job twice.

**Your work**

- **Save As on a design from your account now leaves the account's copy as it was.** Later changes go to the new file. The top bar shows where a design is saved.
- Work you draw while another design is loading from your account is no longer lost without a question.
- "Restore unsaved work?" stays until you answer it. Before, Esc or quitting threw the work away.
- Account saves go one at a time and say "Saved" only when the latest change is saved. A design deleted from your account counts as unsaved, and you can save it there again.
- Quitting waits while an update is being installed. On Windows PCs that use GBurn's software graphics, updates should now stay installed (not yet tried on such a PC).

**Windows**: the installer and the programs are now signed by Fill in the Blank, LLC. Windows may still show a warning for a while.

## 0.4.46

- **Name your design when you save it to your account**: the first File › Save to Account now asks for the name. Before, a new design went up as "Untitled", with no clear way to change that.
- **Rename**: File › Open from Account… now has a Rename button beside each design.
- **A save your account can't take now tells you why**, for example when your plan is full or you are offline. Before, GBurn went on showing "Saving to your account…".

If you have a version older than 0.4.45, please update: 0.4.45 fixed jobs that could burn with too much power on GRBL lasers on your network in the web version, and a beam that stayed on during Pause on GRBL lasers with laser mode off (`$32=0`). From 0.4.25 to 0.4.43, "Start burning" on the review card did nothing.

## 0.4.45

**Important if you use the web version with a GRBL laser on your network (through GBurn Link): jobs could burn with too much power.** GBurn never got to read the laser's own power scale (`$30`) and assumed 1000. On a laser set to 255, for example, everything above about 25 % burned at full power. This is fixed: GBurn now reads the scale. If yours is not 1000, your jobs will burn differently from before, so please make a small test first. Lasers on USB, and the desktop app, read the scale correctly.

- **No more guessing**: if a GRBL laser does not tell GBurn its power scale, GBurn no longer starts a job, fires or frames with the beam on. It asks the laser again and tells you what to set.
- **Pause turns the beam off on GRBL lasers with laser mode off (`$32=0`)**. Before, the beam stayed on while the head stood still. Resume turns it back on. Tested with the real GRBL 1.1 and grblHAL firmware running as simulators, not yet on a laser. Laser mode (`$32=1`) is still the right setting: without it, corners and restarts can burn darker.
- **Faster jobs from the browser**: network GRBL, Marlin and xTool lasers no longer wait for the next line. With simulated lasers, a network GRBL picture that takes 20 seconds at best went from about 110 seconds to 21, Marlin from 17 to about 300 lines a second, and xTool from 16 to about 230. For lasers reached through GBurn Link, please also update GBurn Link.
- **xTool lasers in the desktop app** are no longer held back to about 20 lines a second.
- **Start stays in place** when a job ends. Before, the buttons moved by a row, and a click meant for Start could land on Burn frame.
- **Hidden browser tab**: jobs on network lasers now pause too, like those over USB (not Ruida).
- The questions about unsaved changes and a running job are now in your language.

From 0.4.25 to 0.4.43, "Start burning" on the review card did nothing. If you have one of those versions, please update.

## 0.4.44

**Start works again.** From 0.4.25 to 0.4.43, "Start burning" on the review card closed the card but did not start the job, unless the review was turned off in Settings. Please update. If you turned the review off to get around this, you can turn it back on in Settings: "Review the job before it starts".

- **Faster engraving from the browser**: over USB, a GRBL laser now runs pictures and other detailed work from the web version at full speed. Before, it kept stopping to wait for the next lines: a test picture that should take 78 seconds took 311, and now takes 79. This was measured with a simulated laser. Pause, Stop and the automatic pause when you switch to another browser tab work as before.

If you have a version older than 0.4.40, that release also fixed laser safety faults.

## 0.4.43

**One habit changes:** dragging a corner now follows the "Keep ratio" box, which is ticked by default. Ticked, the picture or shape keeps its proportions; hold Shift while dragging to stretch it freely. Without the tick it is the other way round.

- **Keep ratio when typing**: typing a width or height now always changes the other side to match. Before, the ratio was often lost when a side was not a round number, such as 33.333 mm.
- **Typed numbers count when you leave the box**: with Enter, Tab or a click anywhere. This goes for position, size, scale, rotation, skew and a point's X / Y. Esc puts the old number back. Go to, the console and the controller's settings still need Enter or their button.
- **Number boxes**: a slow click in a box also selects the old number, so typing replaces it.
- **Linux**: `./install.sh remove` also takes GBurn out of the list of programs that open `.gburn` files.

If you have a version older than 0.4.40, please update: 0.4.40 fixed laser safety faults.

## 0.4.42

- **Linux .deb files**: GBurn now also comes as a package for Debian, Ubuntu and Mint, for x86_64 and ARM64. It adds GBurn to the menu, `.gburn` files open in it, and it uninstalls like any other package. The `.tar.gz` files stay.
- **Linux without a graphics driver**: on some systems, such as Ubuntu 24.04 in a virtual machine, GBurn's window did not open. Now it does.
- **Linux docks and taskbars** match the window to GBurn's icon.

If you have a version older than 0.4.40, please update: 0.4.40 fixed laser safety faults.

## 0.4.41

- **Chinese, Japanese and Korean**: letters line up with the rest of the text. On the Mac, the tops of Chinese and Japanese letters were cut off.
- **Import Settings asks first**: it replaces your machines, materials and settings, so GBurn now asks, and offers to export your current settings before it goes on.
- **Updates**: the update window opens by itself only for an urgent update. The Update button in the top bar still shows every new version.

If you have a version older than 0.4.40, please update: 0.4.40 fixed laser safety faults.

## 0.4.40

**This version fixes laser safety faults. Everyone should update.** The fixes are covered by automated tests and simulated machines; they have not been tried on a real laser. Make your first run at low power, stay with the machine and keep its emergency stop within reach.

Laser safety:
- **A job now stops after an error**: when a GRBL or Marlin controller refused a line, GBurn could keep sending the rest of the job. Now it stops and turns the beam off.
- **Beam off during pauses**: the beam is switched off before every timed pause in a job, and Pause on a Ruida no longer sends part of the job twice.
- **Power after switching machines**: one controller's power scale could carry over to the next machine. Now each machine uses its own.
- **Framing**: Frame fits the controller's buffer, so moves are no longer lost on long outlines, and its box is checked against the bed of the connected machine.
- **Marlin**: jobs are sent at a steady pace, without waiting for the window to redraw.
- **In the browser**: a GRBL or Marlin job over USB pauses when its tab is hidden, and Disconnect sends the stop before it closes the port. Other lasers don't pause yet: keep the tab in view.

Still open: on a GRBL laser with laser mode off (`$32=0`), Pause can leave the beam on. Turn laser mode on (`$32=1`), or use Stop.

Also fixed:
- Lead-ins on holes start inside the hole whatever order the shapes were drawn in.
- Variable text keeps its power, cut order and lock, and each job uses one serial number: the one you reviewed.
- Files with a tool change (M6) no longer hang.
- Crashes with some CSV files and fonts.
- Quitting with unsaved work keeps the recovery copy, and saving to your account notices edits made during the save.
- The Linux installer puts the new files in place only once they are copied whole.

## 0.4.39

- **Start from the current position on Klipper, Marlin and Snapmaker**: jobs started from the current position no longer leave the machine's zero shifted on Klipper, Marlin and Snapmaker. This follows each firmware's own documentation and source; it has not been tried on real machines of these types yet. Make the first run with the laser's power off.
- **Help and readmes**: menu paths and device names now match the app, in all 13 languages.

## 0.4.38

- **G-code files that name no unit open in millimetres**: a file without G20 or G21 used to open as inches, 25.4 times too big. GBurn now reads it as millimetres, as GRBL does. A file that says G20 still opens in inches. If an inch file doesn't say so, add a line with G20 at the top.

## 0.4.37

- **Klipper G-code**: for a laser on a 3D printer that runs Klipper, pick Klipper (export a file) under Machine Settings › Controller › Firmware. GBurn writes the power on its own line (M3 S0–255) before each burning move and M5 after it. Your printer.cfg needs a [pwm_tool] section and M3 / M5 macros. Export the file and run it from Mainsail or Fluidd. **Not tried on a real Klipper machine yet**: test on scrap at low power first, and tell us how it goes.
- **Run your own program after export** (desktop): Settings › Laser › Run a program after exporting G-code hands every exported G-code file to a script of yours. It is off until you turn it on, and it stays on your computer: designs, saved machines and imported settings can't set it.
- **A small support line**: after a finished job or export, people on the free plan may see one quiet line about supporting GBurn, at most once in two weeks. Hiding the Donate button hides it too.

## 0.4.36

- **Time estimates match the machine better**: a short move, such as the step to the next engraving line, was timed as if the head ramped up to full speed and back. Engravings with many short lines looked much slower than they are, and only a huge acceleration setting hid it. The estimate now looks ahead from move to move the way GRBL does, so your controller's real acceleration ($120 / $121) is the right number to enter. The job itself burns as before.

## 0.4.35

- **J Tech laser kits on CNC routers** are in Choose your machine: Shapeoko 3, 4 and 5 Pro, Sienci LongMill MK2 and AltMill, X-Carve 1000mm and X-Carve Pro, and Onefinity. Each entry notes J Tech's recommended S max and $32 (laser mode), and the bed is the work area left once the laser is mounted.
- **Updates are hard to miss**: when a newer version is out, the update box opens by itself once per start, and a solid Update GBurn button stays in the top bar until you update.

## 0.4.34

- **Burn frame**: a new button in the laser panel (also Laser › Burn the Frame Outline) burns the box Frame traces, once, with your first burning layer's speed and power, so you can see where the top, bottom and sides of the job will land before running it.
- **Preview follows a fibre (galvo) job** while it marks, by the time since Start.
- **The simulation keeps its place** when you change picture settings (brightness, contrast…) or anything else that changes the job's length.
- **Delete from the layer list**: right-click any line under a layer, hidden or locked ones too.
- **Remove background** says so when there's nothing to remove and points to Crop… for dark shapes touching the edge.
- Clicking a colour with a picture selected makes a new layer in Image mode, so the picture burns.

## 0.4.33

- **ELEGOO Phecda 10W and 20W** are in Choose your machine (400 × 400 mm, GRBL over USB).

## 0.4.32

- **Linux: help when a USB laser won't show or open.** If no USB serial port is found, the device list now says so, and both the desktop app and the online version (on Linux) explain the usual causes: the dialout group, or brltty (a braille service Debian and Ubuntu install) taking the laser's USB chip, as it does with the Creality Falcon and many other diode lasers.

## 0.4.31

- **Ortur Laser Master 2** is in Choose your machine (400 × 430 mm, GRBL over USB).
- Opening a picture whose file isn't really a PNG, JPEG, BMP, GIF or WebP inside (an iPhone HEIC photo renamed .jpg, for example) now says so and suggests saving it as PNG or JPEG.

## 0.4.30

- **Galvo red pointer, explained.** When Laser › Find the Red Pointer Pin finds no output, GBurn now says that some galvos (the Thunder Aurora among them) have a fixed red dot that isn't wired to the control board, so Frame only moves the mirrors.

## 0.4.29

- **Files without an extension open.** A file whose name has no ending (.svg, .png…) is now told by its contents (PNG, JPEG, BMP, GIF, WebP, PDF, EPS, SVG, LightBurn, DXF, .gburn); if the type still can't be told, the message says so plainly.

## 0.4.28

- **Baud rates 38400 and 19200.** Machine Settings › Controller › Baud rate now lists them, for GRBL boards that use them (NEJE Master 2 and other older diode lasers).

## 0.4.27

- **Ruida: Fill layers engrave at full speed again.** Fill scan lines now go to the controller in scan mode, the way RDWorks sends them, so the head reaches the set speed on short lines. Outlines stay in vector mode, and a Fill + Line layer goes as two Ruida layers. An angled fill stays in vector mode.
- **Windows installer.** GBurn-0.4.27-Windows-setup.exe installs GBurn for your user (no administrator rights), adds a Start menu entry and an optional desktop shortcut, opens .gburn files, and comes with an uninstaller. The portable zip is still there.
- **Settings › Keyboard shortcuts.** Change, clear or reset any shortcut, with conflicts shown. Menus show your keys.
- If the laser drops off USB, the message now says the connection dropped instead of showing only Windows' "Access denied".

## 0.4.26

- **Vietnamese (Tiếng Việt).** Settings › General › Language. Words in the shared GWorkshop dialogs follow when the next shared update lands.
- View › Show / Hide Names Under the Tools is translated in every language.
- Update checks now go to the app's new home on GitHub (gworkshopapps/gburn). Older copies keep finding updates through GitHub's redirect.

## 0.4.25

- **Review card before Start works again in the desktop app.** It is meant to show what's about to burn (machine, time, each layer's settings and any warnings) before Start, but the desktop app had been skipping it. Turn it off in Settings if you don't want it.
- **Camera lens measuring.** Camera Overlay › Measure the lens: click along a few edges that are straight on the bed and GBurn works out the lens bend for you.
- **K40 power from the layer.** Machine Settings › K40 power: the layer's power % pulses the beam (as MeerK40t's PPI) instead of the knob alone.
- **Ask us to support your laser.** Help › Ask Us to Support My Laser… (also from the greyed machines in Choose your machine) fills in the support form with what we need to add a new controller.
- **Drag the tools into your own order** on the left rail; View › Reset Layout puts them back.
- **Account and update buttons in the top bar** like GCarve's, a clearer update box, and the shared GWorkshop install window on the Mac.
- Esc now closes Choose your machine and the review card too.

## 0.4.24

- **Looks like GCarve.** The tool rail shows icons only, packed close, with the name on hover (View › Show Names Under the Tools, or Settings, brings the names back). The top bar follows GCarve's order: search, ♥ Donate, Export. Sign in, help, updates and the side panel are in the menus.
- **App icon the same size as GCarve's** in the Dock, taskbar, installer and window.

## 0.4.23

- **GRBL lasers run at full speed.** GBurn sent a job to a USB or network GRBL laser only as often as its window redrew, so engraves with many short moves (pictures, fills) ran slower than in LaserGRBL. The connection now keeps the laser's buffer full by itself.
- **Shorter G-code.** An X or Y that hasn't changed is left out of each line, so a picture engrave sends about a third less over the cable.

## 0.4.22

- **No Donate for supporters.** Pro subscribers and founders no longer see Help › Donate.
- **Fewer false problem reports.** A laser switched off or unplugged while idle is no longer sent as a problem report; a link lost mid-job still is.

## 0.4.21

- **Intel Macs start again.** GBurn quit at launch on Macs with an Intel processor. It now opens on macOS 10.15 (Catalina) and later.
- **Groups inside groups.** Group shapes that are already grouped; Ungroup opens one level at a time. Duplicate and Paste keep groups, text and the shapes' own settings.
- **A lost USB link explains itself.** When the laser's USB port drops, the message says how long it had been connected, and mid-job it tells you how to pick up again with Start here.

## 0.4.20

- **What's on each layer.** The arrow on a layer row folds out a list of its groups and shapes, all burnt with that layer's settings. Click a line to select it, open a group to see its shapes.
- **Names.** Double-click a layer, a group or a shape in the list to name it. Group names are saved with the design.
- **Move and reorder by dragging.** Drag a line onto another layer to move it there, or between lines to change the order. A click on a layer row now only picks the layer; it no longer moves the selected shapes to it.
- **Layer settings in a window.** The settings button on a layer row opens that layer's burn settings in their own window.
- **Align to the bed or a shape.** The Align menu has a switch: line shapes up with the one picked first, or with the bed.
- **Your own tab order.** Drag the Cuts / Properties / Laser tabs to reorder them. View › Reset Layout puts the interface back.

## 0.4.19

- **Box Maker.** Draw › Box Maker makes a finger-jointed box as flat panels laid out on the bed: width, depth, height, material thickness, finger width, with or without a lid, inside or outside sizes.
- **Living Hinge.** Shapes › Living Hinge fills the selected shape's box with rows of cuts so the board bends there, either way round.
- **Crop a picture.** Properties › Crop puts handles on a picture: drag the edges or corners in, Enter crops, Esc leaves it whole.
- **Remove background.** Properties › Remove background turns a picture's background white, so it doesn't burn. The tolerance sets how close a tone must be.
- **Material look.** A picture's Material look list sets the image mode, negative, contrast and sharpening for wood, leather, cardboard, slate and tile, anodised aluminium, or glass and acrylic, as a starting point.
- **Layer rows.** A click anywhere on a layer row picks the layer, and a right-click anywhere on it opens its menu. Before, only the gap by the colour swatch worked.

## 0.4.18

- **Centre and Align are easier to find.** Centre on the Bed and Align sit in the bar above the drawing and in the right-click menu. Align works on a single shape too: it lines up with the bed.
- **Layer menu on the whole row.** Right-click anywhere on a layer row for its menu, Remove included. Removing a layer takes its shapes with it; Undo brings them back.
- **Quit waits for a save.** While a design is saving to your account, Quit waits for it to finish and New / Open are held back. If the save fails, GBurn stays open.
- **Safer file saves.** A design is written beside the old file and swapped in, so a crash or a full disk can't leave a half-written file.

## 0.4.17

- **Update checks every hour.** GBurn now looks for a new version every hour while it stays open, not only when it starts, so the Update ready button shows up without a restart.

## 0.4.16

- **A light look.** Settings › General › Appearance has Dark, Light and Match the system. The panels, bed and grid follow it; dark stays the default.
- Machine type and Firmware (Machine Settings › Controller) are translated in every language.

## 0.4.15

- **Machine type in Machine Settings › Controller.** The page now starts with a Machine type list (G-code laser, Ruida over USB or the network, fibre galvo, K40), so a Ruida or galvo owner can set the machine there. The list of G-code firmwares below it is now called Firmware. Thanks to the makerspace that asked for it.

## 0.4.14

- **Ruida lasers now cut in every direction.** On some Ruida controllers only horizontal lines were cut and everything else ran with the laser off. GBurn now writes the layer's work mode the way RDWorks does. Thanks to the makerspace that tracked it down and tested the fix on their machine.
- The web app no longer hits an error when a GBurn Link connection closes while it is still opening (Firefox).

## 0.4.13

- **Export says which G-code it writes.** The Export button and File › Export name your controller (for example GRBL, grblHAL or FluidNC); if no machine is chosen, the saved message tells you where to pick one.
- **LightBurn's names work in the command search (⌘K):** type "Device Settings", "Save GCode", "Trace Image" and 16 more to find GBurn's command.
- The donate heart moved from beside Export to Help › Donate.
- Preview's "1 2 3" button now reads **Cut order**; "Presets…" is no longer cut short; the layer row's count and summary explain themselves on hover.

## 0.4.12

- **Updates install themselves.** Update now downloads the new version, checks it, puts it in place and restarts GBurn (it used to open the download for you to install by hand). It never restarts while a job is running. If anything fails it falls back to the old way.
- The laser panel's machine button names your machine and opens the list to **change it**.
- **Removing a layer** takes its shapes with it (one Undo brings both back); before, only an empty layer could be removed.
- In the browser, **Save** keeps the design in your account; File › Download a Copy puts one on the computer.

## 0.4.11

- **Dragging a shape moves it.** A quick drag that started just inside a shape's edge drew a selection box instead of moving the shape, and one that started near a corner resized it. The press now counts where the button went down.
- Corner handles reach less on small shapes, and the pointer shows whether a drag will move, resize or turn.
- After you draw a shape the tool goes back to Select, so the next drag moves it (Settings can keep the drawing tool on).
- With the Select tool, the top bar shows the selection's **X, Y, W and H** to type into.
- **Variables** (Edit › Variables): name a size and type the name in the size boxes; sums and units work (`gap * 2 + 1in`). Saved with the design.
- **Favourite machines**: a star on each row of Choose your machine keeps yours at the top.
- LightBurn files keep their dither setting, in and out.

## 0.4.10

- **Tidier settings.** Machine Settings is now eight short pages down the left (Work area, Motion, Framing and safety, Controller, G-code, Galvo, Rotary, Cut order), showing only the ones your laser uses; no page scrolls.
- The cut settings' **More settings** are grouped: Path, Lead-ins and Effects for line layers; Lines and Fill for fills and pictures; Timing and Z for every layer.
- With no laser connected, the laser panel shrinks to two lines (your machine with Connect, the job time with Simulate), so the cut settings fit. Start, Frame and Start from appear once you connect.

## 0.4.9

- **USB lasers that restart when connected** (many ESP32 / STM32 diode lasers): GBurn now reopens the port by itself instead of reporting the laser lost (on Windows this showed "Lost the laser: Access denied").
- **Settings › General › Send problem reports** (on by default) turns error reports off. Signed in on the desktop, a report now carries your account so support can match it; file names and paths are never sent.
- The web version explains what to do when a browser has WebGL turned off, and error reports carry the right version.

Includes everything in 0.4.8 (busy USB / network GRBL ports no longer stop a job; Dutch, Polish, Turkish and Korean; Help opens the online manual).

## 0.4.8

- **GRBL lasers over USB or the network no longer stop part way** when the port is briefly busy (on Windows: "Lost the laser: failed to write whole buffer"). Bytes the port can't take yet wait their turn instead of being dropped.
- The interface is now in **Dutch, Polish, Turkish and Korean** too (12 languages).
- **Help › User Manual** and the **?** button open the manual at [gburn.app/docs](https://gburn.app/docs/) in your language, always the latest.

## 0.4.7

- **Mac: closing the window no longer quits.** GBurn keeps running like other Mac apps: click its Dock icon to bring it back; Quit (⌘Q) ends it. While a job runs the window stays open. Window › Close Window (⌘W).
- **Settings in tabs**: General, Mouse, Design, Laser.
- **Tool bar above the drawing**: the tool you're using, its settings (corner radius for rectangles, sides and star for polygons) and how to use it.
- **The donate button can be hidden**: right-click the ♥ in the top bar, or Settings › General. Help › Donate stays.
- Dialogs: the scroll bar sits against the edge.

Downloads: macOS (universal, signed and notarized), Windows x64, Linux x86_64 / aarch64, GBurn Link for macOS. Check them against SHA256SUMS.txt.

## 0.4.6

- **Galvo lens correction files** (`.cor`): GBurn read the field size in the file wrong (Thunder's Aurora 110 mm file came in as 497 mm, so marks would come out far too small). It now reads the right field (about 132 mm for that file). If you loaded a `.cor` before, load it again in Machine Settings › Galvo.
- GRBL lasers: position reports are read with the shared GRBL code's newer, unit-aware reader.

Downloads: macOS (universal, signed and notarized), Windows x64, Linux x86_64 / aarch64, GBurn Link for macOS. Check them against SHA256SUMS.txt.

## 0.4.5

- **Windows without a graphics driver** (virtual machines, Remote Desktop, older PCs): GBurn no longer closes without a word. It switches to software drawing by itself (Mesa, in the `software` folder: keep it next to gburn.exe); slower, but it works. If even that fails, a message says what to install.
- G-code files you open come in on a Line layer, so they're traced as cuts, not filled.
- Icons: the Windows icon has clear corners, and the Linux menu entry shows GBurn's icon.

Downloads: macOS (universal, signed and notarized), Windows x64, Linux x86_64 / aarch64, GBurn Link for macOS. Check them against SHA256SUMS.txt.

## 0.4.4

- **G-code files open** (.gcode, .nc, .ngc, .tap): their burn moves come in as shapes you can see, edit and burn again. To send a file exactly as it is, use Laser › Run a G-code File.
- Safer while a job runs: nothing can fire, frame, home or jog the laser until you Pause or Stop, from any menu, shortcut, the command palette or automation.
- Resume works on Ruida, galvo and K40; pausing a Marlin laser turns the beam off; a paused Ruida job finishes; a pulled USB cable is noticed.
- GBurn Link only answers gburn.app and only reaches laser ports on your own network.
- Cut settings show the everyday rows first, with the rest under More settings; the machine list shows bed size and power in columns.
- Start here goes through the review card; undo after opening a file can't overwrite it; Current position jobs end where they started.

Downloads: macOS (universal, signed and notarized), Windows x64, Linux x86_64 / aarch64, GBurn Link for macOS. Check them against SHA256SUMS.txt.

## 0.4.3

GBurn 0.4.3: the xTool M1 on older firmware. Manual: [gburn.app/docs/connect](https://gburn.app/docs/connect/).

**xTool M1 (firmware before 40.18), desktop app**
- Laser tab › xTool M1 over USB network (older firmware), or pick the M1 in Choose your machine. Connect the USB cable; GBurn finds the M1 at its usual USB address, or type it in Machine Settings.
- Set Machine Settings › Stock thickness: the M1 focuses by head height.
- Start sends the job; press the M1's button when it lights blue to run it. GBurn shows when it runs and finishes; Stop works from GBurn. Pause with the M1's button. Jog, Home and Frame aren't offered for the M1.
- Laser only, no blade. Newer M1 firmware and the M1 Ultra aren't supported.

**Notes**
- New and not yet tried on a real M1: test at low power on scrap, and keep a hand near Stop.
- The macOS app is signed and notarized. The Windows files are not code-signed yet (SmartScreen: More info, Run anyway).

## 0.4.2

GBurn 0.4.2: the xTool F1 on older firmware. Manual: [gburn.app/docs/connect](https://gburn.app/docs/connect/).

**xTool F1 (firmware before 40.51)**
- Machine Settings › Controller › xTool F1, blue laser or infrared laser, or pick the F1 in Choose your machine. Connect the USB cable; GBurn finds the F1 at its usual USB address, or type it in Machine Settings.
- Start, Pause, Stop, Frame, jog and Home. Frame is beam off unless you set % beam while framing.
- xTool's firmware 40.51 and later closed the connection GBurn uses, so an updated F1 won't connect (GBurn says so). The F1 Ultra, F1 Lite and other xTool network machines aren't supported.

**Notes**
- New and not yet tried on a real F1: run a small orientation test at low power on scrap first, and keep a hand near Stop.
- The macOS app is signed and notarized. The Windows files are not code-signed yet (SmartScreen: More info, Run anyway).

## 0.4.1

GBurn 0.4.1: UV galvo lasers and the xTool S1. Manual: [gburn.app/docs/connect](https://gburn.app/docs/connect/).

**UV galvo lasers (EZCAD2 board)**
- Machine Settings › Galvo › UV, beside Fibre and CO2. Set Frequency on the layer (30–50 kHz is usual). If low values mark darker than high ones, tick Invert power.
- Before Start, GBurn reminds you that UV light at 355 nm is invisible: wear glasses rated for 355 nm and keep the lid shut.
- The Monport UV Galvo and Cloudray TR UV in Choose your machine set it up.

**xTool S1 over USB**
- Machine Settings › Controller › xTool S1 (USB), or pick the S1 in Choose your machine. Close xTool Studio first: it holds the port.
- Jog, Frame (beam off), Home, Start, Pause and Stop; lid-open and flame alarms from the machine show in GBurn. The lid must be closed even to jog or frame.
- USB only. The other xTool machines aren't supported yet: their current firmware uses an encrypted protocol.

**Notes**
- Both are new and not yet tried on a real machine: test at low power on scrap, and keep a hand near Stop.
- The macOS app is signed and notarized. The Windows files are not code-signed yet (SmartScreen: More info, Run anyway).

## 0.4.0

GBurn 0.4.0: K40 lasers, and G-code that suits more firmwares. Manual: [gburn.app/docs](https://gburn.app/docs/).

**K40 lasers (stock M2 / M3 Nano board)**
- Pick "K40 over USB" in the Laser tab (or OMTech K40+ in Choose your machine). Frame, jog, Home, Start, Pause and Stop. File › Export › K40 file (.egv) saves the job for MeerK40t or K40 Whisperer.
- Power is the machine's knob. Frame and jogs are beam-off moves; after a Stop, press Home before the next job.
- Windows: the board needs the WinUSB driver (Zadig) instead of the one LaserDRW installs. Linux: a udev rule for 1a86:5512.
- New and not yet tested on a real K40: try it at low power on scrap.

**G-code for more firmwares** (Machine Settings › Controller)
- New: RepRapFirmware (Duet), Snapmaker, and Marlin with the laser on the fan pin (M106).
- Marlin: the laser now switches on with `M3 I` and every move carries its power. Stock Creality firmware hung on M4, and outlines after a travel move could come out unburnt.
- Pauses and dots now use each firmware's own unit (milliseconds outside GRBL, which counts seconds), so they no longer flash past.
- Fire and Stop use the right commands for each firmware (Stop also switches off a fan-pin laser).

**Also**
- 14 more machines in Choose your machine match a driver: OMTech, Monport, Cloudray and Gweike fibre / CO2 galvos (EZCAD2), Gweike Cloud and Monport MEGAS (Ruida).
- Linux: the computer stays awake during a job, and a USB "Permission denied" says how to fix it. Windows: Print copes with any design name.

**Notes**
- The macOS app is signed and notarized. The Windows files are not code-signed yet (SmartScreen: More info, Run anyway).
- Test at low power on scrap first, and keep a hand near Stop.

## 0.3.2

GBurn 0.3.2: more fixes for problems laser owners keep reporting. Manual: [gburn.app/docs](https://gburn.app/docs/) (Troubleshooting explains each message).

**Ruida: clear messages instead of "busy or paused"**
- No answer at all: check the address, the cable, the network, and that LightBurn isn't holding the port. If answers come from a different address, GBurn names it (the laser's address may have changed).
- Stopped answering after it had answered: look at the panel for an error or an open menu, or a full memory.
- Keeps refusing the data: damaged data, so try another cable or a wired link.
- Couldn't send: the address can't be reached (on a Mac, also check Local Network access).
- These now show in the status bar, not just the Laser tab's log.

**Better time estimates on Ruida**
- On connect, GBurn reads the controller's acceleration and top speeds and offers them for the time estimate (Laser tab › Use it). The readings are shown first, so compare them with the panel.

**Jobs that stop part way**
- GBurn keeps the computer awake while a job runs (Windows and Mac).
- On Windows, a dropped link explains how to turn off USB power saving (USB selective suspend).

Also in 0.3.1: Frame traces only what burns, a GRBL laser mode warning, Rotary › Check the size, the galvo parks after a frame, and Mac Local Network access.

**Notes**
- The macOS app is signed and notarized. The Windows files are not code-signed yet (SmartScreen: More info, Run anyway).
- Test at low power on scrap first, and keep a hand near Stop.

## 0.3.1

GBurn 0.3.1: fixes for problems laser owners keep reporting with other laser software. Manual: [gburn.app/docs](https://gburn.app/docs/).

**Fixed and improved**
- Frame traces only what will burn: no background photo or camera overlay, and a picture only where it has something dark to engrave, not its white or see-through margins (those made frames too big and triggered "outside the bed" warnings).
- GRBL: a warning when the controller's laser mode is off ($32=0), the cause of dark dots at corners and the start of each line.
- A lost connection mid-job says how to pick up again: reconnect, then Preview › ⋯ › Start here.
- Rotary › Check the size: burn a square, type what it measured round the object, and Correct fixes mm per turn (A axis: the diameter). No more trial and error.
- Fibre galvo: the mirrors go back to the centre after a frame.
- Mac: GBurn asks for Local Network access properly, so a Ruida over Ethernet or Wi-Fi can connect on macOS 15 and newer.
- The Mac installer window shows where to drag GBurn.

**Notes**
- The macOS app is signed and notarized. The Windows files are not code-signed yet (SmartScreen: More info, Run anyway).
- Test at low power on scrap first, and keep a hand near Stop.

## 0.3.0

GBurn 0.3.0: everything added since 0.2.0. Manual: [gburn.app/docs](https://gburn.app/docs/).

**Tested on real machines**
- Thunder Laser Nova 63 (Ruida) over USB: connect, status, position, the controller's bed, jog and Frame (beam off). Jobs not run on it yet.
- Thunder Laser Aurora 8 (EZCAD2 fibre galvo) over USB: set-up, frame and real marks. Swap X / Y and a scale fix line it up.

**New**
- Languages: Japanese and Simplified Chinese, beside Spanish, French, German, Italian and Brazilian Portuguese.
- Review before burn: Start shows the machine, size, time and every layer's settings first (Settings can turn it off).
- Choose your machine: a list of about 190 lasers sets the work area, home corner and controller.
- The laser panel (jog, Start, Pause, Stop, Frame, Simulate, Start from) sits under every tab and names the laser in use.
- Machine Settings in pages; inches or mm in every setting.
- Ruida over USB (desktop and browser), controller files, settings and info; Marlin and Smoothieware controllers.
- Trace over a picture by hand: lock it faded on a layer that never burns.
- Opening a LightBurn file starts a new design and keeps its groups.
- The Mac menu bar, double-click a .gburn in Finder to open it, a phone layout for the browser version.
- Help › Report a Problem sends what went wrong.

**Fixed**
- Ruida Frame no longer turns the beam on (the move command's red-light flag fired the laser on the Nova).
- Ruida jogs were relative moves; galvo USB reads and multi-packet jobs; dialogs that shifted when switching tabs.

**Notes**
- The macOS app is signed and notarized. The Windows files are not code-signed yet (SmartScreen: More info, Run anyway).
- Test at low power on scrap first, and keep a hand near Stop.

## 0.2.0

GBurn 0.2.0: everything added since 0.1.0, and the manual at [gburn.app/docs](https://gburn.app/docs/).

**New**
- PCB files: Gerber (copper, mask, silkscreen, outline) and Excellon drill files from KiCad, Eagle and Altium.
- Pictures follow the layer's scan angle, and can be resampled to the layer's scan resolution.
- Fill layers: edge loops after the fill, a fill inset, and evenly spread lines.
- Arrange › Edit Cut Order: click shapes in the order to cut them.
- Arrays (grid, circular, along a path) copy whole shapes; variable text counts up across the copies, with a per-text Offset.
- Material Library entries stay linked to the layers that use them.
- Saving G-code or a Ruida file advances serial numbers and CSV rows, as Start does.
- Text: Fit to can shrink a whole line; font search, favourites and hidden fonts.
- G-code: M73 progress lines; start / end G-code tags ({minutes}, {diameter}, bed size, name, date).
- Nodes › Sharp corner; View › Flash the Layer's Shapes; Line tool ⇧ = 15° steps.
- The progress bar shows about how long is left; Start reads "Start · rotary" while the rotary is on.
- Files given on the command line open (Windows "Open with", Linux file managers).
- Help › Documentation opens the online manual.

**Fixed**
- Arrays used to drop text settings and groups, and circular arrays didn't turn pictures.
- How Do I… answers used some old menu names.

**Notes**
- The Ruida and galvo drivers are still untested on real machines: frame first and test at low power on scrap.
- The macOS app is not notarized and the Windows files are not code-signed yet (see the README for the first start).

## 0.1.0

First public desktop build of GBurn.

**Highlights**
- Laser design: shapes, curves, text in any font (on a path, single-line fonts), QR / Data Matrix / barcodes, booleans, offsets, nodes, arrays, nesting, pages.
- Layers with line, fill, offset fill and image modes; kerf, tabs, lead-ins, overscan, ramps, sub-layers; material library and test patterns.
- Pictures: many dithering modes, adjustments, tracing, 3D slices.
- Preview in time order with a speed control and a material look.
- Lasers: GRBL (USB, network), Ruida (network, USB), EZCAD2 fibre galvo (USB). Frame, start, pause, stop; rotary; print and cut; camera overlay; variable text.
- Opens SVG, DXF, PDF, AI, EPS, HPGL and LightBurn projects; exports G-code, Ruida .rd, SVG, DXF, PDF and LightBurn projects.
- Asks before closing with unsaved work, and stops the laser if you close during a job.

**Notes**
- No account needed on the desktop; signing in adds cloud designs shared with gburn.app.
- The Ruida and galvo drivers are new and have only been tested against stand-ins, not real machines yet: frame first and test at low power on scrap.
- The macOS app is not notarized and the Windows files are not code-signed yet (see the README for the first start).
- Windows was self-checked under Wine; the Linux builds start and draw in a container. Linux ARM64 is untested on real hardware.
