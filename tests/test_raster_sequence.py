# SPDX-License-Identifier: MPL-2.0
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'tools'))
from desktop_project import ProjectError
from engine_schema import transition


class RasterSequenceTests(unittest.TestCase):
    def test_clock_and_pattern(self):
        def validate(pattern, steps=40, easing='linear'):
            transition(dict(duration_ms=600, easing=easing,
                            effect=dict(kind='raster_sequence', steps=steps, pattern=pattern)))

        push = dict(kind='push', stride=20)
        validate(push)
        validate(dict(kind='rule', asset='gra/wipe', stride=8))
        validate(dict(kind='drift_blend', offset=-256, stride=8))
        for pattern in [dict(kind='push'), dict(kind='unknown'), dict(kind='mosaic', size=1),
                        dict(kind='sweep', stride=0), dict(kind='rule', asset='../x', stride=1),
                        dict(kind='comb', columns=1, pairs=5), dict(kind='fields', levels=True)]:
            with self.subTest(pattern=pattern), self.assertRaises(ProjectError):
                validate(pattern)
        with self.assertRaises(ProjectError):
            validate(push, steps=0)
        with self.assertRaises(ProjectError):
            validate(push, easing='smooth')
