"""Eye light localization for fixed frontal windows in the V15.4 study."""
import numpy as np

from verify import require

CENTERS = dict(f1=(397, 505), m1=(394, 497))

REFS = {
    'f1': ('f9d6ec7c2d2b99b8ec3afe8cd554aef6c1467c07d2d3267e2c0aac2df6b6fbfe',
           [[265, 292], [389, 292]]),
    'm1': ('6ae62e65de9f72ece17bf4dcc70bdd62cd5afed2a1c709482f1f2de5516a6f54',
           [[266, 274], [390, 274]])
}


def centroid(image, centers):
    """Upper pupil window, no image warp. Coordinates are percent of interpupil spacing."""
    y = image @ [.2126, .7152, .0722]
    spacing = float(centers[1][0]-centers[0][0])
    eyes = []
    for cx, cy in centers:
        xx, yy = np.meshgrid(np.arange(cx-20, cx+21), np.arange(cy-15, cy+1))
        dx, dy = (xx-cx)*100./spacing, (yy-cy)*100./spacing
        mask = (dx**2+dy**2 < 7.5**2) & (dy > -5.)
        luma = y[yy[mask], xx[mask]]
        xy = np.stack([dx[mask], dy[mask]], axis=1)
        eye = {}
        for threshold in (112, 128, 144):
            weights = np.maximum(luma-threshold, 0.)
            require(weights.sum() > 0., 'No incident glint detected')
            eye[str(threshold)] = np.average(xy, axis=0, weights=weights).tolist()
        eyes.append(eye)
    return dict(centers=centers, eyes=eyes, mean128=np.mean([e['128'] for e in eyes], axis=0).tolist())
