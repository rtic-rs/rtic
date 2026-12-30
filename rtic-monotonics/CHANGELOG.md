# Change Log

All notable changes to this project will be documented in this file.
This project adheres to [Semantic Versioning](http://semver.org/).

For each category, *Added*, *Changed*, *Fixed* add new entries at the top!

## Unreleased

### Fixed

- ESP32-C6 SYSTIMER: avoid wiping `timer_unit_sel` / `timer_unit0_work_en` register bits on `write()`, remove redundant `.try_into().unwrap()` in `set_compare()`, and save/restore `mstatus.MIE` in `pend_interrupt()`
- STM32, SysTick and Silabs monotonic macros accept a `u32` or `u64` typed tick rate

## v3.1.0 - 2026-11-25

### Added

- Re-export `rtic_time::Ticker`

## v3.0.0 - 2026-10-21

### Changed

- [breaking] Interrupt based monotonics take their interrupt `Priority` in `start()`, `Priority::rtic_default()` keeps the old behavior
- [breaking] Updated fugit dependency to v0.6.0
- The preludes now also export `rtic_time::Timebase`
- [breaking] STM32 and Silabs chips are now selected via the chip feature on your own
  `stm32-metapac`/`silabs-metapac` dependency; the per-chip features are removed (see README)
- [breaking] Silabs monotonics are selected with `silabs_letimer0`, `silabs_rtcc` and
  `silabs_timer0`-`silabs_timer9`; the per-family features are removed
- [breaking] Silabs LETIMER `Mono::start()` no longer takes the timer and CMU objects
- STM32 monotonics no longer use a build script
- `stm32-metapac` (`>=16`), `imxrt-ral` (`>=0.5.4`) and `silabs-metapac` (`>=0.4`) accept any
  newer release, so the dependency can unify with your HAL's copy

### Fixed

- Silabs monotonics enable their bus clock in a critical section; the CMU `CLKEN` registers also
  gate other peripherals, so the read-modify-write could race with a HAL enabling one of them

## v2.2.1 - 2026-07-24

### Fixed

- docs.rs build failed because the documentation feature set enabled `silabs` without selecting a chip

## v2.2.0 - 2026-07-23

### Changed

- STM32's monotonics now derive the timer counter size from the pac register definition
- Updated rp235x-pac dependency to v0.2.0
- Panic if STM32 prescaler value would overflow
- nRF91 monotonics now select a TrustZone security domain explicitly via `-s`/`-ns` features. The `nrf9160` feature is now a deprecated alias for `nrf9160-ns` (same non-secure behavior as before)

### Added

- Silabs `TIMER0`-`TIMER9` monotonics
- Silabs (EFR32, EFM32) support using the inbuilt RTCC / LETIMER peripherals
- nRF9151 and nRF9161 support (RTC and TIMER monotonics), backed by `nrf9120-pac`
- Secure and non-secure variants for all nRF91 chips: `nrf9160-s`/`nrf9160-ns`, `nrf9151-s`/`nrf9151-ns`, `nrf9161-s`/`nrf9161-ns`
- Cortex-M `systick` can be configured with its external clock source

### Fixed

- `assert`s in macro expansions can no longer be shadowed.

## v2.1.0 - 2025-06-22

### Changed

- Updated esp32c3 dependency to v0.28.0
- Updated esp32c3 dependency to v0.27.0

### Added

- `SYSTIMER` based monotonic for the ESP32-C6

## v2.0.3 - 2024-10-23

### Added

- RP235x support

### Changed

- Updated esp32c3 dependency to v0.26.0
- Update `esp32c3` dependency

### Fixed

- STM32: Make initialization more deterministic
- STM32: Fix race condition that caused missed interrupts

## v2.0.2 - 2024-07-05

### Added
- `SYSTIMER` based monotonic for the ESP32-C3

### Fixed

- Fix `stm32` monotonic for timer peripherals with only two clock compare modules

## v2.0.1 - 2024-06-02

### Changed

- Make monotonics created with their respective macros public

## v2.0.0 - 2024-05-29

### Changed

- Replace `atomic-polyfill` with `portable-atomic`
- Rework all timers based on `rtic-time 2.0.0`
- Most timer tick rates are now configurable
- Tweak `build.rs` to avoid warnings in Nightly 1.78+
- Removed unused `rust-toolchain.toml`
- RP2040 PAC 0.6 support

## v1.5.0 - 2024-01-10

### Changed

- Using `embedded-hal` 1.0.

## v1.4.1 - 2023-12-06

### Fixed

- Fix race condition in `nrf::timer`.
- Fix race condition in `nrf::rtc`.
- Fix errata in `nrf::rtc`.
- Add internal counter integrity check to all half-period based monotonics.
- Apply race condition fixes from `rtic-time`.

## v1.4.0 - 2023-12-04

### Fixed

- **Soundness fix:** Monotonics did not wait long enough in `Duration` based delays.

### Changed

- Bump `rtic-time`

## v1.3.0 - 2023-11-08

### Added

- i.MX RT support

### Fixed

- Fix STM32 rollover race condition
- Fix STM32 support for other chip families

## v1.2.0 - 2023-09-19

### Added

- STM32 support.
- `embedded-hal` 1.0.0-rc.1 `DelayUs` support

## v1.1.0 - 2023-08-29

### Added

- Feature `systick-64bit` to get 64-bit backed `TimerInstantU64` instead of `TimerInstantU32` from the SysTick-based monotonic timer

## v1.0.1 - 2023-08-20

### Added

- RP2040 PAC 0.5 support
- nRF52xxx, nRF9160, nRF5340 Timer and RTC monotonics
- Interrupt tokens for `Systick` and `rp2040` to make sure an interrupt handler exists

### Changed

- Bump `embedded-hal-async`

### Fixed

- Unmask the `rp2040` interrupt
- Use `$crate` and fully qualified paths in macros

## v1.0.0 - 2023-05-31
