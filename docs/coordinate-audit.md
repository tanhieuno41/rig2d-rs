# Soát toạ độ và animation — báo cáo

Ngày: 2026-11-29. Trọng tài: mã nguồn runtime chính thức của Esoteric Software (nhánh 4.2),
cộng một bản port Python độc lập (`tools/reference_pose.py`) đọc đúng ngữ nghĩa timeline.

## Cách đo

Hai phép đo, vì setup pose không đủ để bắt lỗi animation:

1. `examples/dump_bones.rs` — ma trận thế giới ở setup pose, so với `tools/reference_bones.py`.
2. `examples/dump_pose.rs` — ma trận thế giới ở **nhiều thời điểm** của một animation, so với
   `tools/reference_pose.py`. Đây mới là phép thử bắt được "animation nhảy loạn".

Fixtures: `spineboy-pro.json` (Spine 4.2.22, chính thức, 67 bone, 7 IK + 8 transform) và
`1_Khunglong_rt.json` của bạn (Spine 3.8.99, 29 bone, 2 IK).

## Bốn lỗi tìm được

### 1. Bộ lấy mẫu bỏ qua key thiếu thuộc tính (nặng nhất — chính là "nhảy loạn")

Định dạng chỉ ghi một kênh khi nó **đổi**. Key thiếu `x` nghĩa là **x = 0** tại khung đó.

Code cũ lọc bỏ mọi key không khai báo thuộc tính đang hỏi:

```rust
fn defining(keys, prop) -> Vec<usize> {
    (0..keys.len()).filter(|i| keys[i].prop(prop).is_some()).collect()   // sai
}
```

Hậu quả: những khung bị bỏ đi không còn tham gia nội suy, nên giá trị **nhảy cóc** qua chúng.
Trong spineboy có **172 timeline** bị ảnh hưởng:

| Kênh | Số timeline có key bị bỏ trống |
|---|---|
| rotate | 64 |
| translate.y | 39 |
| translate.x | 35 |
| scale.x / scale.y | 16 / 16 |
| shear.x | 2 |

Ví dụ cụ thể — `death.rear-upper-arm.translate`:

```json
[{"time":0.4667}, {"time":0.6667,"x":-35.02,"y":-16.62}]
```

Key đầu không có `x`/`y`. Đúng phải là 0 → 0.4667 giữ nguyên gốc rồi mới đi tới -35.02.
Code cũ bỏ hẳn key 0.4667 nên nội suy sai toàn bộ đoạn.

Đã sửa: mọi key đều tham gia; key thiếu kênh đóng góp giá trị mặc định.

### 2. Rotate của Spine 4.x ghi bằng `"value"`, không phải `"angle"`

4.1 trở lên đổi tên trường. Struct chỉ có `angle`, nên **mọi animation 4.x xoay về 0**:

```rust
#[serde(alias = "value")]   // thêm vào
pub angle: f64,
```

3.8 ghi `"angle"`, 4.x ghi `"value"` — giờ đọc được cả hai.

### 3. Scale thiếu kênh phải mặc định 1, không phải 0

`eval_f64` dùng `unwrap_or(0.0)` chung cho mọi kênh. Với scale, key thiếu `x` nghĩa là
**hệ số 1**; đọc thành 0 làm bone bị bóp về 0 rồi bung ra — đúng kiểu "giật".
Thêm `eval_f64_default(keys, prop, time, default)` và dùng `1.0` cho scale.

### 4. `inherit` chưa từng được áp dụng

Hai lỗi chồng nhau: engine không có khái niệm này, **và** trường không được đọc vì struct
đặt tên `transform` trong khi file ghi `"inherit"`, thiếu `rename`.

Hậu quả: `back-foot-tip` / `front-foot-tip` của spineboy khai báo `noRotationOrReflection`
(giữ bàn chân phẳng khi chân vung) nhưng bị xoay theo cha — lệch **74.1** và **61.4** đơn vị.

Đã port đủ 5 nhánh theo `Bone.java`, đọc được cả `inherit` (4.x) lẫn
`inheritRotation`/`inheritScale` (3.8).

## Bốn solver viết lại theo source

| Solver | Trước | Sau |
|---|---|---|
| IK 1-bone & 2-bone | giải tam giác bằng `acos` | port nguyên `IkConstraint.apply` |
| Transform constraint | sửa `pose.rotation` trực tiếp | sửa ma trận thế giới + `updateAppliedTransform()` |
| Path constraint | tra `lengths` lệch một bậc | đi đúng polyline đã làm phẳng |
| `updateAppliedTransform` | không có | port từ `Bone.java` |

Solver IK cũ bỏ qua: dấu scale âm (`os1`/`os2`/`s2`), scale không đều (reference giải
phương trình bậc bốn), `softness`, độ lệch khớp `os`, và việc đặt `shear` cha về 0.

Transform constraint cũ sửa góc cục bộ; reference sửa **ma trận thế giới** rồi suy ngược.
Khác biệt lộ ra ngay khi cha có scale hoặc shear.

## Kiểm thử trước đây không bắt được gì

`testdata/golden.json` sinh từ engine JS tham chiếu — mà engine đó:

* dùng đúng solver IK đơn giản cũ,
* chưa từng có `pathPoints`, nên **path constraint chưa bao giờ chạy** (fixture ghi số sai),
* thiếu `updateAppliedTransform`.

Nghĩa là fixture **khoá lại hành vi sai** và test luôn xanh dù Rust sai. Đã port cả bốn
solver sang `G:\spine\rig2d\src\runtime.js` và sinh lại fixture; nay golden phủ cả
IK, transform constraint và path constraint.

## Kết quả

Đo trên `walk` của khunglong, **7 thời điểm** (0 → 0.9 s):

| | Trước | Sau |
|---|---|---|
| Bone lệch | 23 / 29 | **2 / 29** |
| Sai số lớn nhất | 20.74 | 0.53 |

Đo trên `walk` của spineboy, 5 thời điểm: **18/18 bone không bị constraint chạm tới khớp
tuyệt đối, sai số 0.**

```
115 test passed / 0 failed · 0 warning
```

Ảnh kiểm tra bằng mắt: `checks/walk-b.png` (t=0), `checks/walk-c.png` (t=0.308 s),
`checks/walk-d.png` (t=0.743 s) — tư thế liền mạch, đầu bên phải, đuôi bên trái, khớp với
ảnh render tham chiếu trong `_spinecli\png\`.

## Còn lại

Hai bone `chan_p` / `chan_t` của khunglong lệch **0.53 / 0.26** đơn vị (trên rig ~1000 đơn vị,
tức 0.05%). Vị trí khớp tuyệt đối, chỉ góc IK lệch ~0.65°.

Nguyên nhân đã khoanh vùng: thứ tự áp constraint. Reference chạy constraint theo `order`,
rồi **duyệt lại bone** sau mỗi constraint; engine đang dựa vào danh sách `cache` dựng sẵn
một lần. Với rig có cả IK và transform constraint cùng chạm một nhánh thì hai cách cho ra
kết quả khác nhau.

Bước tiếp theo nếu cần đưa về 0 tuyệt đối: dựng lại `update_world_transform` theo đúng
`Skeleton.updateWorldTransform` của reference và thêm test khoá kết quả.
