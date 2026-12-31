#!/usr/bin/env bash
# tools/mc/firnc.sh -- path of the newest installed compiler; the gates use it unless FIRNC is set.
ls -d /root/.firn/versions/*/bin/firnc 2>/dev/null | sort -V | tail -1
