# SPDX-License-Identifier: MPL-2.0
"""Run with python3 -B tools/test_ci_package.py."""
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import ci_package as ci


def pe_header(machine):
    dos = b'MZ'.ljust(60, b'\0') + (128).to_bytes(4, 'little')
    return dos.ljust(128, b'\0') + b'PE\0\0' + machine.to_bytes(2, 'little')


class WindowsPackage(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.binary = Path(root.name) / 'crysirror.exe'
        self.output = Path(root.name) / 'dist'

    @patch('platform.machine', return_value='AMD64')
    def test_packages_follow_executable_even_under_emulation(self, _machine):
        for runner, machine, arch in [('X64', 0x8664, 'x86_64'), ('ARM64', 0xAA64, 'arm64')]:
            with self.subTest(arch=arch), patch.dict(os.environ, RUNNER_ARCH=runner):
                self.binary.write_bytes(pe_header(machine))
                package = ci.desktop(self.binary, 'windows', self.output)
                name = f'crysirror-windows-{arch}'
                self.assertEqual(package.name, name + '.zip')
                with ZipFile(package) as archive:
                    self.assertEqual(archive.namelist(), [name + '/build.json', name + '/crysirror.exe'])
                    self.assertEqual(archive.read(name + '/crysirror.exe'), self.binary.read_bytes())

    @patch.dict(os.environ, RUNNER_ARCH='ARM64')
    def test_wrong_target_rejected_before_packaging(self):
        self.binary.write_bytes(pe_header(0x8664))
        with self.assertRaisesRegex(ValueError, 'arm64.*x86_64'):
            ci.desktop(self.binary, 'windows', self.output)
        self.assertFalse(self.output.exists())

    def test_bad_or_unsupported_pe(self):
        for data in [b'', bytes(64), pe_header(0xAA64)[:-1], pe_header(0x014c)]:
            self.binary.write_bytes(data)
            with self.assertRaises(ValueError):
                ci.windows_arch(self.binary)


if __name__ == '__main__':
    unittest.main()
