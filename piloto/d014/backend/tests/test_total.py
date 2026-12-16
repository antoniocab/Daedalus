import unittest
from src.total import respuesta


class Total(unittest.TestCase):
    def test_vacio(self):
        self.assertEqual(respuesta([]), {"total": 0})

    def test_importes(self):
        self.assertEqual(respuesta([100, 25]), {"total": 125})
