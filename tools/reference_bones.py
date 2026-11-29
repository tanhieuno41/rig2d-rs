"""Reference bone world transforms, ported line for line from Spine's Bone.java.

Used to audit the Rust runtime: the setup pose needs no constraints, so any bone
matrix that differs here is a bug on our side, not a matter of blend weights.
"""
import json
import math
import sys

DEG = math.pi / 180.0


def atan2_deg(y, x):
    return math.atan2(y, x) / DEG


class Bone:
    def __init__(self, data, parent, skeleton_scale=(1.0, 1.0), skeleton_xy=(0.0, 0.0)):
        self.data = data
        self.parent = parent
        self.skeleton_scale = skeleton_scale
        self.skeleton_xy = skeleton_xy
        self.x = data.get("x", 0.0)
        self.y = data.get("y", 0.0)
        self.rotation = data.get("rotation", 0.0)
        self.scale_x = data.get("scaleX", 1.0)
        self.scale_y = data.get("scaleY", 1.0)
        self.shear_x = data.get("shearX", 0.0)
        self.shear_y = data.get("shearY", 0.0)
        self.inherit = data.get("inherit", "normal")
        self.a = self.b = self.c = self.d = 0.0
        self.world_x = self.world_y = 0.0

    def update_world(self):
        x, y = self.x, self.y
        rotation, scale_x, scale_y = self.rotation, self.scale_x, self.scale_y
        shear_x, shear_y = self.shear_x, self.shear_y
        sx, sy = self.skeleton_scale

        if self.parent is None:
            rx = (rotation + shear_x) * DEG
            ry = (rotation + 90 + shear_y) * DEG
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
            rx = (rotation + shear_x) * DEG
            ry = (rotation + 90 + shear_y) * DEG
            la = math.cos(rx) * scale_x
            lb = math.cos(ry) * scale_y
            lc = math.sin(rx) * scale_x
            ld = math.sin(ry) * scale_y
            self.a = pa * la + pb * lc
            self.b = pa * lb + pb * ld
            self.c = pc * la + pd * lc
            self.d = pc * lb + pd * ld
            return

        if self.inherit == "onlyTranslation":
            rx = (rotation + shear_x) * DEG
            ry = (rotation + 90 + shear_y) * DEG
            self.a = math.cos(rx) * scale_x
            self.b = math.cos(ry) * scale_y
            self.c = math.sin(rx) * scale_x
            self.d = math.sin(ry) * scale_y
        elif self.inherit == "noRotationOrReflection":
            sx2 = 1.0 / sx
            sy2 = 1.0 / sy
            pa *= sx2
            pc *= sy2
            s = pa * pa + pc * pc
            if s > 0.0001:
                s = abs(pa * pd * sy2 - pb * sx2 * pc) / s
                pb = pc * s
                pd = pa * s
                prx = atan2_deg(pc, pa)
            else:
                pa = 0.0
                pc = 0.0
                prx = 90 - atan2_deg(pd, pb)
            rx = (rotation + shear_x - prx) * DEG
            ry = (rotation + shear_y - prx + 90) * DEG
            la = math.cos(rx) * scale_x
            lb = math.cos(ry) * scale_y
            lc = math.sin(rx) * scale_x
            ld = math.sin(ry) * scale_y
            self.a = pa * la - pb * lc
            self.b = pa * lb - pb * ld
            self.c = pc * la + pd * lc
            self.d = pc * lb + pd * ld
        elif self.inherit in ("noScale", "noScaleOrReflection"):
            rotation *= DEG
            cos, sin = math.cos(rotation), math.sin(rotation)
            za = (pa * cos + pb * sin) / sx
            zc = (pc * cos + pd * sin) / sy
            s = math.sqrt(za * za + zc * zc)
            if s > 0.00001:
                s = 1.0 / s
            za *= s
            zc *= s
            s = math.sqrt(za * za + zc * zc)
            if self.inherit == "noScale" and ((pa * pd - pb * pc < 0) != (sx < 0 != sy < 0)):
                s = -s
            rotation = math.pi / 2 + math.atan2(zc, za)
            zb = math.cos(rotation) * s
            zd = math.sin(rotation) * s
            shear_x *= DEG
            shear_y = (90 + shear_y) * DEG
            la = math.cos(shear_x) * scale_x
            lb = math.cos(shear_y) * scale_y
            lc = math.sin(shear_x) * scale_x
            ld = math.sin(shear_y) * scale_y
            self.a = za * la + zb * lc
            self.b = za * lb + zb * ld
            self.c = zc * la + zd * lc
            self.d = zc * lb + zd * ld
        else:
            raise SystemExit(f"unknown inherit {self.inherit}")

        self.a *= sx
        self.b *= sx
        self.c *= sy
        self.d *= sy


def main():
    path = sys.argv[1]
    data = json.load(open(path, encoding="utf-8"))
    by_name = {}
    bones = []
    for bd in data["bones"]:
        parent = by_name.get(bd.get("parent"))
        bone = Bone(bd, parent)
        by_name[bd["name"]] = bone
        bones.append(bone)
    for bone in bones:
        bone.update_world()

    print(f"{'bone':<24} {'worldX':>10} {'worldY':>10} {'a':>9} {'b':>9} {'c':>9} {'d':>9}  inherit")
    for bone in bones:
        print(
            f"{bone.data['name']:<24} {bone.world_x:>10.3f} {bone.world_y:>10.3f}"
            f" {bone.a:>9.5f} {bone.b:>9.5f} {bone.c:>9.5f} {bone.d:>9.5f}  {bone.inherit}"
        )


if __name__ == "__main__":
    main()
