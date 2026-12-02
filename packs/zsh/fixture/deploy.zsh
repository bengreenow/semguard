#!/usr/bin/env zsh
# ============ DEPLOY ============
# TODO: fix later
# Refactored deployment
# JIRA-42
# Note:
# Legacy script
# Deploy service
# 🚀 ship it
deploy() {
  # old_var=1
  eval "$CMD"
  host=`hostname`
  cd /tmp/build
  sudo rm -rf /tmp/build/cache
  if [[ -n "$1" ]]; then
    if [[ -n "$2" ]]; then
      if [[ -n "$3" ]]; then
        if [[ -n "$4" ]]; then
          if [[ -n "$5" ]]; then
            echo "$host"
          fi
        fi
      fi
    fi
  fi
}
