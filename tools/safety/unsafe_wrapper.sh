#!/usr/bin/env bash
# usage: unsafe_wrapper.sh <module>  -- prints a program that type-checks the module.
# A method module asked for by name must not be imported twice.
sed -e "/^import $1\$/d" -e "s/@MODULE@/$1/" "$(dirname "$0")/unsafe_wrapper.fi.in"
