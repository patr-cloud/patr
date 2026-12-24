#!/usr/bin/env bash
set -eu
printf 'postgres://app:hunter2@db.internal.example.com:5432/app\n' > database-url.txt
