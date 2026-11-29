"""Reference pose at any time, ported from the Spine runtimes.

Bones use Bone.java; timelines use the Animation timeline conventions: rotate,
translate, shear are offsets from the bind pose, scale is a factor, and a key that
omits a channel means that channel's default at that frame.
"""
import json
import math
import sys

DEG = 180 / math.pi
RAD = math.pi / 180


def norm_angle(a):
    """Spine stores rotate offsets; the sampler keeps them unwrapped."""
    return a


def curve_factor(curve, pct):
    # 3.8 flattens the bezier onto the key as curve/c2/c3/c4, where the first
    # spelling doubles as the time component. Normalise before use.
    if isinstance(curve, (int, float)):
        curve = [curve]
    if curve is None:
        return pct
    if curve == "stepped":
        return 0.0
    if curve == "linear":
        return pct
    if isinstance(curve, list) and len(curve) >= 4:
        x1, y1, x2, y2 = curve[0], curve[1], curve[2], curve[3]
        cx = 3 * x1
        bx = 3 * (x2 - x1) - cx
        ax = 1 - cx - bx
        cy = 3 * y1
        by = 3 * (y2 - y1) - cy
        ay = 1 - cy - by
        fx = lambda u: ((ax * u + bx) * u + cx) * u
        fy = lambda u: ((ay * u + by) * u + cy) * u
        dfx = lambda u: (3 * ax * u + 2 * bx) * u + cx
        u = pct
        for _ in range(8):
            d = fx(u) - pct
            if abs(d) < 1e-6:
                break
            s = dfx(u)
            if abs(s) < 1e-6:
                break
            u = min(1.0, max(0.0, u - d / s))
        return fy(u)
    return pct


def flattened_curve(key):
    """The curve of a key, assembling 3.8's flattened quad if that is the spelling."""
    curve = key.get("curve")
    if isinstance(curve, (int, float)) and all(k in key for k in ("c2", "c3", "c4")):
        return [curve, key["c2"], key["c3"], key["c4"]]
    return curve


def sample(keys, channels, time, defaults):
    """Value of every channel at `time`.

    Every key takes part in the interpolation; a key that omits a channel
    contributes that channel's default.
    """
    if not keys:
        return None
    times = [k.get("time", 0.0) for k in keys]
    if time <= times[0]:
        return {c: keys[0].get(c, defaults[c]) for c in channels}
    if time >= times[-1]:
        return {c: keys[-1].get(c, defaults[c]) for c in channels}
    lo = 0
    for i in range(len(times) - 1):
        if times[i] <= time <= times[i + 1]:
            lo = i
            break
    hi = lo + 1
    span = times[hi] - times[lo]
    pct = 0.0 if span == 0 else (time - times[lo]) / span
    f = curve_factor(flattened_curve(keys[lo]), pct)
    out = {}
    for c in channels:
        va = keys[lo].get(c, defaults[c])
        vb = keys[hi].get(c, defaults[c])
        out[c] = va + (vb - va) * f
    return out


class Bone:
    def __init__(self, data, parent, sx=1.0, sy=1.0, wx=0.0, wy=0.0):
        self.data = data
        self.parent = parent
        self.skeleton_scale = (sx, sy)
        self.skeleton_xy = (wx, wy)
        self.length = data.get("length", 0.0)
        self.setup = {
            "x": data.get("x", 0.0),
            "y": data.get("y", 0.0),
            "rotation": data.get("rotation", 0.0),
            "scaleX": data.get("scaleX", 1.0),
            "scaleY": data.get("scaleY", 1.0),
            "shearX": data.get("shearX", 0.0),
            "shearY": data.get("shearY", 0.0),
        }
        self.pose = dict(self.setup)
        self.inherit = data.get("inherit", "normal")
        self.a = self.b = self.c = self.d = 0.0
        self.world_x = self.world_y = 0.0

    def update_world(self):
        x, y = self.pose["x"], self.pose["y"]
        rotation = self.pose["rotation"]
        scale_x, scale_y = self.pose["scaleX"], self.pose["scaleY"]
        shear_x, shear_y = self.pose["shearX"], self.pose["shearY"]
        sx, sy = self.skeleton_scale

        if self.parent is None:
            rx = (rotation + shear_x) * RAD
            ry = (rotation + 90 + shear_y) * RAD
            self.a = math.cos(rx) * scale_x * sx
            self.b = math.cos(ry) * scale_y * sx
            self.c = math.sin(rx) * scale_x * sy
            self.d = math.sin(ry) * scale_y * sy
            self.world_x = x * sx + self.skeleton_xy[0]
            self.world_y = y * sy + self.skeleton_xy[1]
            return

        pa, pb, pc, pd = self.parent.a, self.parent.b, self.parent.c, self.parent.d
        self.world_x = pa * x + pb * y + self.parent.world_x
        self.world_y = pc * x + pd * y + self.parent.world_y

        if self.inherit == "normal":
            rx = (rotation + shear_x) * RAD
            ry = (rotation + 90 + shear_y) * RAD
            la, lb = math.cos(rx) * scale_x, math.cos(ry) * scale_y
            lc, ld = math.sin(rx) * scale_x, math.sin(ry) * scale_y
            self.a = pa * la + pb * lc
            self.b = pa * lb + pb * ld
            self.c = pc * la + pd * lc
            self.d = pc * lb + pd * ld
            return
        if self.inherit == "onlyTranslation":
            rx = (rotation + shear_x) * RAD
            ry = (rotation + 90 + shear_y) * RAD
            self.a = math.cos(rx) * scale_x
            self.b = math.cos(ry) * scale_y
            self.c = math.sin(rx) * scale_x
            self.d = math.sin(ry) * scale_y
        elif self.inherit == "noRotationOrReflection":
            sx2, sy2 = 1 / sx, 1 / sy
            pa *= sx2
            pc *= sy2
            s = pa * pa + pc * pc
            if s > 0.0001:
                s = abs(pa * pd * sy2 - pb * sx2 * pc) / s
                pb = pc * s
                pd = pa * s
                prx = math.degrees(math.atan2(pc, pa))
            else:
                pa = pc = 0.0
                prx = 90 - math.degrees(math.atan2(pd, pb))
            rx = (rotation + shear_x - prx) * RAD
            ry = (rotation + shear_y - prx + 90) * RAD
            la, lb = math.cos(rx) * scale_x, math.cos(ry) * scale_y
            lc, ld = math.sin(rx) * scale_x, math.sin(ry) * scale_y
            self.a = pa * la - pb * lc
            self.b = pa * lb - pb * ld
            self.c = pc * la + pd * lc
            self.d = pc * lb + pd * ld
        else:
            rotation *= RAD
            cos, sin = math.cos(rotation), math.sin(rotation)
            za = (pa * cos + pb * sin) / sx
            zc = (pc * cos + pd * sin) / sy
            s = math.hypot(za, zc)
            if s > 0.00001:
                s = 1 / s
            za *= s
            zc *= s
            s = math.hypot(za, zc)
            if self.inherit == "noScale" and ((pa * pd - pb * pc < 0) != (sx < 0 != sy < 0)):
                s = -s
            rotation = math.pi / 2 + math.atan2(zc, za)
            zb, zd = math.cos(rotation) * s, math.sin(rotation) * s
            shear_x *= RAD
            shear_y = (90 + shear_y) * RAD
            la, lb = math.cos(shear_x) * scale_x, math.cos(shear_y) * scale_y
            lc, ld = math.sin(shear_x) * scale_x, math.sin(shear_y) * scale_y
            self.a = za * la + zb * lc
            self.b = za * lb + zb * ld
            self.c = zc * la + zd * lc
            self.d = zc * lb + zd * ld

        self.a *= sx
        self.b *= sx
        self.c *= sy
        self.d *= sy


def main():
    path, anim, times = sys.argv[1], sys.argv[2], [float(t) for t in sys.argv[3:]]
    data = json.load(open(path, encoding="utf-8"))
    by_name, bones = {}, []
    for bd in data["bones"]:
        b = Bone(bd, by_name.get(bd.get("parent")))
        by_name[bd["name"]] = b
        bones.append(b)

    timeline = (data.get("animations") or {}).get(anim) or {}
    bone_tl = timeline.get("bones") or {}

    for time in times:
        for b in bones:
            b.pose = dict(b.setup)
        for name, tl in bone_tl.items():
            b = by_name.get(name)
            if not b:
                continue
            v = sample(tl.get("rotate"), ["value", "angle"], time, {"value": 0.0, "angle": 0.0})
            if v is not None:
                key = v.get("value") if "value" in v else None
                raw = tl["rotate"][0]
                # The sampler above used whichever spelling the file uses.
                b.pose["rotation"] += v["value"] if "value" in raw else v["angle"]
            v = sample(tl.get("translate"), ["x", "y"], time, {"x": 0.0, "y": 0.0})
            if v is not None:
                b.pose["x"] += v["x"]
                b.pose["y"] += v["y"]
            v = sample(tl.get("scale"), ["x", "y"], time, {"x": 1.0, "y": 1.0})
            if v is not None:
                b.pose["scaleX"] *= v["x"]
                b.pose["scaleY"] *= v["y"]
            v = sample(tl.get("shear"), ["x", "y"], time, {"x": 0.0, "y": 0.0})
            if v is not None:
                b.pose["shearX"] += v["x"]
                b.pose["shearY"] += v["y"]

        for b in bones:
            b.update_world()
        print(f"# t={time}")
        for b in bones:
            print(
                f"{b.data['name']:<24} {b.world_x:>10.3f} {b.world_y:>10.3f}"
                f" {b.a:>9.5f} {b.b:>9.5f} {b.c:>9.5f} {b.d:>9.5f}"
            )


if __name__ == "__main__":
    main()
