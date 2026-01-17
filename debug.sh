#!/bin/bash

# Debug script for mattland-rust compositor
# Helps debug issues with specific applications like micro and chrome

LOG_FILE="/tmp/mattland-rust-debug.log"
BACKEND="${1:-winit}"  # winit or udev

echo "=========================================="
echo "mattland-rust Debug Mode"
echo "=========================================="
echo "Backend: $BACKEND"
echo "Log file: $LOG_FILE"
echo ""
echo "This will log:"
echo "  - Window creation and destruction"
echo "  - Surface commits and configure events"
echo "  - Focus changes"
echo "  - Client connections"
echo "  - Keyboard/pointer events"
echo ""
echo "To test:"
echo "  1. Launch micro: micro test.txt"
echo "  2. Launch chrome: google-chrome"
echo "  3. Watch logs: tail -f $LOG_FILE | grep -E '(micro|chrome|WINDOW|COMMIT|FOCUS)'"
echo ""
echo "Press Ctrl+C to stop"
echo "=========================================="
echo ""

# Clear old log
> "$LOG_FILE"

# Set environment variables for detailed logging
export RUST_BACKTRACE=1
export RUST_LOG=trace

# Run with logging - redirect both stdout and stderr to log file
# Use exec to ensure proper cleanup on exit
if [ "$BACKEND" = "udev" ]; then
    MATTLAND_RUST_FORCE_UDEV=1 cargo run >> "$LOG_FILE" 2>&1
    EXIT_CODE=$?
else
    MATTLAND_RUST_FORCE_WINIT=1 cargo run >> "$LOG_FILE" 2>&1
    EXIT_CODE=$?
fi

# Ensure log is flushed
sync

echo ""
echo "=========================================="
echo "Compositor exited (exit code: $EXIT_CODE)"
echo "Log saved to: $LOG_FILE"
echo ""
echo "Log file size: $(du -h "$LOG_FILE" | cut -f1)"
echo ""
echo "To analyze logs:"
echo "  grep -E '(micro|chrome)' $LOG_FILE"
echo "  grep -E '(WINDOW|COMMIT|FOCUS)' $LOG_FILE"
echo "  grep -E '(ERROR|error|panic)' $LOG_FILE"
echo "  tail -100 $LOG_FILE  # Last 100 lines"
echo "=========================================="

