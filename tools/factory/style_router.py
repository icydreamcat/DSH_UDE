#!/usr/bin/env python3
"""Run the weighted style router from the Factory directory."""
from __future__ import annotations

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from skill_factory.router import main  # noqa: E402

raise SystemExit(main())
