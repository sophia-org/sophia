"""Keep the independent channel reference exact for both compiler generations."""
import unittest

from sandbox_profiles import reference_profile


class ChannelProfileTest(unittest.TestCase):
    program = b'(allow file-read* process-exec* file-map-executable (extension "procage.exec.program"))\n'
    ioctl = b"(deny file-ioctl (ioctl-command #x80017472))\n"
    literal = b'(deny file-read* (literal "/procage.exec.program/#x80017472"))\n'

    def test_only_the_two_complete_rules_change(self):
        original = self.program + self.literal + self.ioctl
        decimal = b"(deny file-ioctl (ioctl-command 2147578994))\n"
        native = b"(allow file-read* process-exec* file-map-executable (program-file))\n"
        self.assertEqual(reference_profile(original, program_file=False, decimal_ioctl=False), original)
        self.assertEqual(reference_profile(original, program_file=False, decimal_ioctl=True),
                         self.program + self.literal + decimal)
        self.assertEqual(reference_profile(original, program_file=True, decimal_ioctl=True),
                         native + self.literal + decimal)

    def test_missing_changed_or_repeated_rule_refuses_the_reference(self):
        for profile in [self.program, self.ioctl, self.program * 2 + self.ioctl,
                        self.program + self.ioctl * 2, self.program + self.ioctl.replace(b"deny", b"allow")]:
            with self.subTest(profile=profile), self.assertRaises(ValueError):
                reference_profile(profile, program_file=True, decimal_ioctl=True)
