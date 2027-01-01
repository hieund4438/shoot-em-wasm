"""Turns the KEMAR head measurements into kemar.bin, which the desktop app uses for 3D sound.

Needs numpy, and as input two arrays saved with numpy.save: the responses (directions, samples, ears) at
44.1 kHz and the directions (azimuth, elevation, ...) in degrees, with ear 0 facing azimuth 90.

    python make.py responses.npy directions.npy kemar.bin

The output is little-endian i16, 1.0 = 8192: for elevations from -40 to 90 in steps of 10 degrees, for
azimuths from 0 (ahead) to 180 (behind) in steps of 15, for the near and then the far ear, 64 samples of
a minimum-phase response. The delay between the ears is left out; the app works it out itself.
"""

import sys

import numpy as np

SIZE, TAPS, RATE = 2048, 64, 44100
ir, where = np.load(sys.argv[1]), np.load(sys.argv[2])
loud = np.abs(np.fft.rfft(ir, SIZE, axis=1))
azimuth, elevation = where[:, 0] % 360, where[:, 1]

# What all directions have in common belongs to the loudspeaker, the microphone and the ear canal.
area = np.cos(np.radians(elevation)) + 0.02
count = {e: (elevation == e).sum() for e in set(elevation)}
area /= [count[e] for e in elevation]
common = np.sqrt(np.einsum("i,ijk->j", area, loud**2) / area.sum() / 2)
loud /= np.maximum(common, common.max() * 0.01)[None, :, None]
# The loudspeaker had no deep notes, and there the head makes no difference anyway.
freq = np.fft.rfftfreq(SIZE, 1 / RATE)
low = np.searchsorted(freq, 200)
loud[:, :low] = loud[:, low : low + 1]


def response(power):
    """The shortest filter with this loudness per frequency."""
    cepstrum = np.fft.irfft(np.log(np.maximum(power, 1e-3)), SIZE)
    cepstrum[1 : SIZE // 2] *= 2
    cepstrum[SIZE // 2 + 1 :] = 0
    h = np.fft.irfft(np.exp(np.fft.rfft(cepstrum)), SIZE)[:TAPS]
    h[TAPS // 2 :] *= np.cos(np.linspace(0, np.pi / 2, TAPS // 2)) ** 2
    return h


out = []
for e in range(-40, 91, 10):
    ring = np.flatnonzero(elevation == e)
    for a in range(0, 181, 15):
        away = np.abs(azimuth[ring] - a)
        away = np.minimum(away, 360 - away)
        near = np.argsort(away, kind="stable")[:2]
        if len(ring) == 1 or away[near[0]] < 1e-6:
            power = loud[ring[near[0]]]
        else:
            share = away[near[1]] / away[near].sum()
            power = loud[ring[near[0]]] * share + loud[ring[near[1]]] * (1 - share)
        out += [response(power[:, ear]) for ear in (0, 1)]
out = np.round(np.array(out) * 8192)
assert np.abs(out).max() < 32767, np.abs(out).max()
out.astype("<i2").tofile(sys.argv[3])
