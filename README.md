# VescCanStudio

VescCanStudio is a tool for watching and sending frames on a CAN bus, made for
devices that speak the libVescCan protocol (VESC controllers, HotSwap, MUX and
others). It shows frames live, decodes them into named values, plots them, and
lets you build a frame from a form and send it once or periodically. Plain raw
CAN frames are supported too.

It works with a CANable adapter running **SLCAN** or **candleLight (gs_usb)**
firmware, on Windows, Linux and macOS.

The user interface is in English and Polish; the switch is in the top right
corner.

## Built on

- **[libVescCan](https://github.com/AlvaroBajceps/libVescCan)** (MIT license).
  This C library does all the frame encoding and decoding and is built into the
  program. It is a submodule in `vendor/libVescCan`, at commit `ec357df` from
  [AlvaroBajceps/libVescCan#19](https://github.com/AlvaroBajceps/libVescCan/pull/19)
  (named STATUS_13 and heartbeat fields, STATUS_9 current in 4 mA steps). The
  submodule files are left unchanged. During the build, `build.rs` fixes the
  reading of unsigned numbers in a copy of the headers.
- **[cangaroo](https://github.com/normaldotcom/cangaroo)** (a fork of
  [HubertD/cangaroo](https://github.com/HubertD/cangaroo)) inspired the window
  layout and the way of working. VescCanStudio was written from scratch in Rust
  and contains no cangaroo code.

## Running the prebuilt files

The prebuilt files are kept locally in `dist/`, which is not in the
repository. They need no installation. Checksums are in `dist/SHA256SUMS.txt`.

- **Windows (x64):** run `windows-x64/VescCanStudio.exe`. The file is not
  signed, so SmartScreen may show a warning. It does not need the Visual C++
  Redistributable.
- **Linux (x86_64, glibc 2.28 or newer):** copy
  `VescCanStudio-linux-x64.tar.gz` to the Linux machine, then in the folder
  with that file:

  ```sh
  tar xzf VescCanStudio-linux-x64.tar.gz
  ./VescCanStudio
  ```

- **macOS (11 or newer, Apple Silicon and Intel):** **this file has not been
  run on any Mac yet.** Copy `VescCanStudio-macos-universal.tar.gz` to the Mac,
  then in the folder with that file:

  ```sh
  tar xzf VescCanStudio-macos-universal.tar.gz
  ./VescCanStudio
  ```

  The file has no Apple developer signature or notarization, so macOS may block
  it. If you know where the file came from and trust it, allow it in Privacy &
  Security settings. If the program does not start, build it on the Mac itself.

Drivers and permissions are described in the
[adapter section](#preparing-the-adapter).

### Preparing the adapter

The flashed firmware decides whether the adapter works as SLCAN or
candleLight.

#### Windows

- **SLCAN:** the adapter shows up as a COM port.
- **candleLight:** the interface must use the WinUSB driver. If connecting
  fails, close other programs that use the adapter. If that does not help, set
  WinUSB with [Zadig](https://zadig.akeo.ie). Make sure the candleLight
  interface is selected, because changing the driver of another device can
  disable it.

#### Linux

- **SLCAN:** the port is usually `/dev/ttyACM0`. Add yourself to the `dialout`
  group (`uucp` on Arch), then log out and back in:

  ```sh
  sudo usermod -aG dialout "$USER"
  ```

- **candleLight:** create the file `/etc/udev/rules.d/70-candlelight.rules`:

  ```
  SUBSYSTEM=="usb", ATTR{idVendor}=="1d50", ATTR{idProduct}=="606f", TAG+="uaccess"
  SUBSYSTEM=="usb", ATTR{idVendor}=="1209", ATTR{idProduct}=="2323", TAG+="uaccess"
  ```

  Reload the rules, then unplug and replug the adapter:

  ```sh
  sudo udevadm control --reload
  ```

  For another supported adapter, add its IDs. The full list is in
  `KNOWN_IDS` in `src/can/gsusb.rs`.

  The program talks to the adapter directly over USB. While connected it
  detaches the `gs_usb` driver, so the `canX` interface **disappears**. On
  disconnect it hands the adapter back to the driver. The `canX` interface then
  has to be configured and brought up again.

- **Window:** X11 needs the `libxkbcommon-x11` library (Debian/Ubuntu:
  `sudo apt install libxkbcommon-x11-0`). If the program exits with a graphics
  or Wayland connection error (as happened in WSLg), turn on software
  rendering:

  ```sh
  LIBGL_ALWAYS_SOFTWARE=1 ./target/release/VescCanStudio
  ```

#### macOS

- **SLCAN:** choose a `/dev/cu.*` port. `/dev/tty.*` ports are hidden, because
  opening them can wait for a signal from the device.
- **candleLight:** the program connects directly over USB. No driver should be
  needed, but this has not been checked on a Mac.

## Usage

1. Choose the adapter and bitrate, then click **Connect**. If the adapter is
   not listed, click **Refresh**. Demo mode lets you try the program without
   hardware, and saved recordings are listed as adapters too (see
   [Recording and playback](#recording-and-playback)).
2. **Listen only** means the adapter neither transmits nor acknowledges frames
   (ACK). If there is no other active node on the bus, nobody will acknowledge
   frames.
3. The left section shows raw frames: **Header, Type, DLC and Payload**. The
   right one is a live tree of libVescCan frames: devices by VESC ID, each with
   **Command** and **Status** folders, and frames inside them by command
   number. Frames with a command unknown to libVescCan are in the **Unknown**
   folder. Empty folders are hidden. TX frames are listed under the device they
   were sent to. Clicking a device or folder row collapses or expands it. The
   selection is shared by both sections. Clicking **VESC ID** (the column
   header or the number itself) only switches the whole column between decimal
   and `0xXX`. The VESC ID filter accepts both forms.
4. Each device also has a **Data** folder: every value decoded from its status
   frames, one under another (voltage, current, ERPM, temperatures and so on),
   always the latest.
5. **In order** and **By ID** only apply to the RAW section: the first shows
   the history, the second groups frames. **Pause** freezes the whole view,
   but reception continues.
6. At the bottom you can build a libVescCan or RAW frame and see what will be
   sent. **Send once** sends it a single time. After **Add to list** you can
   turn on **Periodic** (at least 5 ms). **Set values** and **Hex** switch how
   the transmit list shows each frame: as the decoded command (e.g.
   `Current: 2.000 A`) or as bytes.
7. **Ramp** (in the transmit list, for libVescCan commands with a number)
   makes a periodic frame move to a new value gradually instead of in one
   step, over the **Ramp time** set next to it (0.1 s to 10 min). Editing the
   value of a running frame starts a new ramp from the value last sent. Only
   numbers ramp; flags and options change at once.
8. **STOP transmitting** or **Esc** stops all periodic transmissions. Then,
   to every device that was sent a current, duty, brake current or RPM
   command (`SET_DUTY`, `SET_CURRENT`, `SET_CURRENT_BRAKE`, `SET_RPM` and their
   relative and handbrake variants), it sends that command once with the value
   zero, so that the motors stop sooner. **Disconnect** and closing the
   program send the same zeros. None of the transmissions starts by itself
   when the program starts.
9. **PL / EN** in the top right corner switches the program between Polish
   and English.

> **STOP is not a safety switch.** A zero current lets the motor coast, and
> `SET_POS` gets no zero, because there is no safe position to send. In SLCAN
> STOP also does not remove frames the adapter has already accepted, and those
> can still reach the bus. When the connection is lost, no zeros can be sent.
> When testing with a motor, have a separate hardware way to cut the power.

The CubeMars option for SET_POS divides the sent value by 100. Only turn it on
for controllers that need it.

### Lost connection

If the adapter stops responding (e.g. the cable is pulled), the program shows
a red warning, stops all periodic transmissions and tries to connect to the
same adapter again every second. After it succeeds, it says that the
connection was reset. **Periodic transmissions stay off** and have to be
turned on again by hand. **Stop reconnecting** gives up.

### Recording and playback

**Record** writes every RX and TX frame to a file, as it arrives, until you
click the button again. Files go to the `recordings` folder next to the
program (**Recordings folder** opens it) and are named after the UTC time,
e.g. `VescCanStudio-2026-12-12_01-30-00UTC.log`. The format is the candump log
format (`candump -L`), which other CAN tools read as well:

```
(1765503000.123456) rx 00000917#0000096A00360126
```

To play a recording back, choose it in the adapter list and click
**Connect**. Frames appear at their original pace in the tables and charts.
Nothing is sent to a real bus during playback: frames you send are only shown.
Logs from Linux `candump -L` can be played too (put them in the same folder,
with the `.log` extension).

### HotSwap, SET_CONFIG and device-dependent frames

The meaning of some frames' bytes depends on the VESC ID. For IDs other than
those listed, the program shows the raw bytes and does not guess their
meaning:

| Frame | Recognized devices |
|---|---|
| `SET_CONFIG` (103) | HotSwap (`0x92`), Analog MUX (`0xA0`) |
| `STATUS_13` (43) | HotSwap (`0x92`) |
| `HEARTBEAT_STATUS` (235) | the first byte is common to all, the second only for HotSwap (`0x92`) |

- `STATUS_9` has a new layout and **is not compatible with older firmware**.
  Such frames have the same number and length, so the program cannot always
  tell them apart and may show wrong values.
- `MUX_CONFIG_1` (33) is no longer in libVescCan. The Analog MUX is configured
  with `SET_CONFIG`. A previously saved frame 33 will not be sent.
- Time to target and battery numbers are not plotted, because some of their
  values have a special meaning, e.g. "no data".
- A frame of the right length whose contents libVescCan rejects (e.g. a charge
  above 100%) is marked "bad data" in the tree.

> **`SET_CONFIG` sets the whole device state, not one option.** The state stays
> active with no time limit, also after STOP and disconnecting, and a wrong
> setting can cut the power. That is why a confirmation has to be ticked before
> sending from the libVescCan form.
> Changing the frame or the VESC ID clears it, and a frame added to the list
> keeps it. **RAW frames need no confirmation.**

### Values and charts

Clicking a frame in any table opens the **Details** panel: the header
breakdown, the payload, all values and charts of the numeric variables.
**Close** hides the panel.

- After clicking a frame in the tree or in the RAW **By ID** view, the values
  update live. In the RAW **In order** view the panel shows the clicked frame,
  and an amber line marks it on its charts. **Show latest** switches back to
  live values.
- **Chart** chooses what to plot. The choice applies to that kind of frame and
  is shared by all VESC IDs. Each variable has its own chart, and all share a
  time axis, the same as the "Time s" column.
- **Pin** keeps a chart visible after you click another frame. This lets you
  compare e.g. the current of two motors, or a command with its response.
- **Recording time** (from 10 s to 1 h, default 1 min) sets how much chart
  data to keep. All correctly decoded libVescCan frames are kept, including
  those that were not clicked and those hidden by the filter. After
  lengthening the time, data removed earlier does not come back; shortening it
  removes older data right away.
- Dragging pans the charts, Ctrl + wheel zooms them, and a double click or
  **Whole recording** returns to the live view. **Pause** freezes the charts
  too.

The chosen charts, recording time and language are remembered, but **chart
data is only in memory** and is lost when the program closes or you click
**Clear**. To keep frames, use **Record**. The limit is 2.5 million samples
(about 120 MB); beyond it the oldest are removed earlier. Points on a chart are
joined by a straight line, also when no frames arrived for a while.

Settings from when the program was called LibVescCan Studio or VESC CAN Studio
are copied on the first start. The old folder stays in place.

## Limitations

- Only classic CAN (up to 8 bytes) is supported, no CAN FD.
- One connection at a time. SocketCAN is not supported.
- With candleLight a TX row appears after the adapter confirms the frame. With
  SLCAN it only means the frame **was handed to the adapter**, not that it
  reached the bus.
- Frame times are measured by the computer, not the adapter. They are not
  suitable for precise interval measurements.
- The history holds 100,000 frames. When the program cannot keep up with
  reception, some frames may be dropped. Frames dropped by the program are
  counted.
- Playback always runs from start to end at the original pace, with no pause
  or seeking.
- **The macOS build has never been run on a Mac.**

## Building

You need a current [Rust](https://rustup.rs) (2024 edition; tested with
1.100.1) and a C compiler:

| System | C compiler |
|---|---|
| Windows | Visual Studio Build Tools, the "Desktop development with C++" workload |
| Linux | `gcc`, e.g. `sudo apt install build-essential` |
| macOS | `xcode-select --install` |

In the folder with `Cargo.toml`:

```sh
git submodule update --init
cargo run --release
```

The finished program is a single file: `target/release/VescCanStudio` (with
`.exe` on Windows). Each version is easiest to build on its target system.

## License

VescCanStudio is released under the MIT license, see [LICENSE](LICENSE).
The libVescCan library has its own MIT license
([vendor/libVescCan/LICENSE](vendor/libVescCan/LICENSE)). Other libraries built
into the program have their own licenses. `Cargo.lock` lists them.
