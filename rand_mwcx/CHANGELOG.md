# Changelog
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](http://keepachangelog.com/en/1.0.0/)
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]
### Changed
- The jump functions of `Mwc128X`, `Mwc192X`, and `Mwc128X32` use Montgomery
  multiplication, which makes them 30 to 100 times faster ([#128])

[#128]: https://github.com/rust-random/rngs/pull/128

## [2026-11-15]
Initial release, with the generators `Mwc128X`, `Mwc192X`, `Mwc64X32`, and
`Mwc128X32` ([#125]).

[#125]: https://github.com/rust-random/rngs/pull/125
