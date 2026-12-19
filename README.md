# cputemps

Shows CPU and GPU temperature, clock speed and thermal throttling in a terminal
window, and logs how much throttling happened. Written for the RK3588.

## Install

    cargo install --path .
    cputemps

Quit with `q`, Esc or Ctrl-C. The Settings button picks a color scheme: classic,
dark, solarized dark or light, 1337 haxor (green phosphor) or amber. All but classic need a
terminal with 24-bit color.

## Log

Each run appends to `~/cputemps.log`: how long each CPU cluster and the GPU were
throttled, and how far the clock was capped.

    2026-12-18 16:55:12  ran 7s
      cpu4-cpu5 throttled 6s (85.4%), speed cap avg 59% of max, lowest 1416 MHz, step 2

Sampling is twice a second. A hard reset or `kill -9` loses the current run.

## Configuration

The first run creates `~/.config/cputemps/` with:

- `config.ini`: `platform = <name>` and `theme = <name>`
- `config-rk3588.ini`: the thermal zone to read for each core and the GPU

To add a board, write `config-<name>.ini` and set `platform = <name>`. Zone names
are the contents of `/sys/class/thermal/thermal_zone*/type`.

Cores, the GPU and throttling state are detected at run time. The board needs a
cpufreq cooling device per cluster; without one `cputemps` exits with an error.

## License

MIT, see [LICENSE](LICENSE).
