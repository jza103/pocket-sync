Pocket Manager
==============

A tool for managing an Analogue Pocket SD card. Nothing to install: it's one
program that opens its window in Microsoft Edge (or your default browser).

Putting it on your card
-----------------------
1. Copy this whole "PocketManager" folder to the root of your Pocket's SD card,
   so you have  E:\PocketManager\PocketManager.exe  (your drive letter may differ).
2. Double-click PocketManager.exe. It finds the card it's on and opens it.

You can also run it from anywhere else and pick the card in the window.

The first time you run it Windows may say "Windows protected your PC" because
the program isn't signed. Click "More info", then "Run anyway".

A small black window stays open while the app runs. It closes by itself a few
seconds after you close the app's browser window.

Where things are kept
---------------------
Everything the app saves lives in the "data" folder next to the exe:

  data\settings   your settings and your list of extra core sources
  data\cache      downloaded file cache
  data\logs       log files (useful if something goes wrong)
  data\removed    files moved here by "Clean Up" when "move to a backup
                  folder" is ticked

To remove the app completely, delete the PocketManager folder.

Adding core sources
-------------------
Open "Core Sources" and paste a GitHub repository (for example
someone/openfpga-SNES) or a link to a JSON feed in the openFPGA Library
format. The newest release is used, and its cores appear in Update and Cores.

Cleaning up a card
------------------
Open "Clean Up" and press "Scan card". The app reads which cores are on the
card and lists leftovers from cores that aren't there any more. Games and
saves are never ticked unless you tick them yourself.

Based on Pocket Sync by Neil Morrison (AGPL-3.0). Source code:
https://github.com/jza103/pocket-sync
