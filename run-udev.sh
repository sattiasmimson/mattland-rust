#!/bin/bash

# Simple script to run mattland-rust in udev mode with logging

LOG_FILE="/tmp/mattland-rust.log"

echo "Starting mattland-rust in udev mode..."
echo "Logs will be written to: $LOG_FILE"
echo ""
echo "Press Shift+T to open a window"
echo "Press Alt+Esc to exit"
echo ""

# Clear old log
> "$LOG_FILE"

# Run with logging
MATTLAND_RUST_FORCE_UDEV=1 cargo run 2>&1 | tee "$LOG_FILE"

echo ""
echo "Compositor exited. Log saved to: $LOG_FILE"








