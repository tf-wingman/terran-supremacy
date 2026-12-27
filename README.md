# Terran Supremacy

Design software on a space map. A ship represents a component, a bridge represents a connection, and notes describe the behavior you want. Captain Emma can operate the map and coordinate Codex or OpenCode sessions on your machine.

![Atlas Commerce in the orbital view, with Orders API selected between a storefront, a database, a cache and a payments satellite](v2/notes/orbit.png)

## Launch v2

On a Linux machine with Rust, PostgreSQL 18 and the Bevy system dependencies installed, run the following from the repository root.

```sh
cd v2
scripts/play
```

The native game starts fullscreen. **F11** toggles the window, **F1** opens the flight manual and **Esc** backs out to the command deck. For a browser session, use `scripts/play --web` and open http://127.0.0.1:7420/ after the build finishes.

## First flight

1. Select **Orders API** on the sample map and press **Z** to fly in. Follow a bridge marker to the next service. **F** fits the map and **M** switches to a flat system diagram.
2. Use **Ctrl+Shift+N** for your own project. Drag a ship out of the hangar. Pull a connection from a side port and press **E** to describe the selected component or connection.
3. Click Emma to type. **F3** toggles dictation and **F4** toggles a live conversation. The microphone starts off.
4. Select the work you want to delegate, choose **Plan** and confirm the scope. Continue drawing outside the lock. Review the proposal in **Fleet**. Only your approval starts implementation.

The gear opens **View and sound**. Choose a sky, adjust the music and effects, or switch between the original scores *Orbital Dawn* and *Voyage*.

## Versions

- [v2](v2/) contains the diagram editor, local agent host and browser launcher. Diagram editing works without model credentials. Agent sessions and voice can incur provider charges.
- [v1](v1/) preserves the earlier station-building prototype.
