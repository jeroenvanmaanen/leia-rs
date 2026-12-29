#!/bin/bash

set -e

BIN="$(cd "$(dirname "$0")" ; pwd)"

CARGO_RUN_FLAGS=(--features="build-binary")
if [[ ".$1" == '.--release' ]]
then
    CARGO_RUN_FLAGS+=(--release)
    shift
fi

RUST_LOG='info'
if [[ ".$1" == '.--debug' ]]
then
  RUST_LOG=debug
  shift
elif [[ ".$1" == '.--trace' ]]
then
  RUST_LOG=trace
  shift
fi

export RUST_LOG
export RUST_BACKTRACE=1
export RUST_ERROR_LOCATION=1
cargo run "${CARGO_RUN_FLAGS[@]}" -- "$@"
