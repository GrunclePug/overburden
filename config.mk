# Build configuration, included by the Makefile.

APP = overburden
PREFIX ?= /usr/local
CARGO ?= cargo
INSTALL ?= install
# Keep target/ under this many GiB (see the sweep target).
TARGET_MAX ?= 6
# What to add to the silent game. `make build FEATURES=` needs no ALSA.
FEATURES ?= sound
