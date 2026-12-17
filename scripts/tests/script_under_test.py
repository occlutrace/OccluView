"""Load scripts whose file names are not valid Python module names.

The loader returns the executed module so a test can call into it.
"""

import importlib.util
import sys
from pathlib import Path


def load(relative_path: str, module_name: str):
    """Execute the script at ``relative_path`` as ``module_name`` and return it."""
    scripts_dir = str(Path(__file__).resolve().parents[1])
    if scripts_dir not in sys.path:
        sys.path.insert(0, scripts_dir)
    path = Path(scripts_dir) / relative_path
    spec = importlib.util.spec_from_file_location(module_name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module
