# Soát toạ độ và animation — báo cáo

Ngày: 2026-11-29 (bản 2). Trọng tài: mã nguồn runtime chính thức của Esoteric Software
(`Animation.ts`, `CurveTimeline`, `SkeletonJson.readCurve`, `Bone.ts`, `IkConstraint`,
`TransformConstraint`, `PathConstraint`), cộng các bản port Python độc lập trong `tools/`.

## Cách đo

Ba phép đo, vì mỗi phép bắt được một loại lỗi khác nhau:

1. `examples/dump_bones.rs` — ma trận thế giới ở setup pose, so với `tools/reference_bones.py`.
2. `examples/dump_pose.rs` — ma trận thế giới ở **nhiều thời điểm**, so với `tools/reference_pose.py`.
3. `tools/find_jumps.py` — lấy mẫu dày 60 fps rồi tìm khung hình có bước nhảy **cô lập** so với
   các khung lân cận. Phép này không cần bản tham chiếu nên bắt được cả lỗi mà bản tham chiếu
   cũng mắc phải.

Fixtures: `spineboy-pro.json` (4.2.22, 67 bone) và `1_Khunglong_rt.json` (3.8.99, 29 bone).

## Lỗi tìm được ở bản này

### 1. Curve lưu toạ độ tuyệt đối, không phải chuẩn hoá (nguyên nhân chính)

`Curve` chỉ giữ **4 số đầu** của mảng, và coi chúng là control point chuẩn hoá 0..1. Cả hai đều sai:

**a. Mảng có 4 số cho *mỗi kênh*.** `translate`/`scale`/`shear` có 2 kênh nên mảng có 8 số.
Đọc 4 số đầu rồi dùng chung cho cả `x` và `y` khiến kênh `y` chạy bằng easing của `x`.
spineboy có **172 timeline** như vậy.

**b. Control point nằm trong không gian (time, value) tuyệt đối.** Một key rotate từ -32.82° tới
-70.59° mang `cy1 = -42.69` — đó là **độ**, không phải phân số. Đưa số này vào công thức
chuẩn hoá làm giá trị nổ tung: `rear-foot-target` nhảy từ -105 lên **10547** đơn vị.

Thuật toán đúng (`CurveTimeline.setBezier` + `getBezierValue`): Spine làm phẳng mỗi đường cong
thành **9 điểm mẫu** bằng sai phân tiến, rồi đọc lại bằng nội suy tuyến tính. Đã port nguyên văn.

### 2. 3.8 và 4.x dùng **hai quy ước khác nhau**

Đây là lý do con rồng (3.8) chạy được còn spineboy (4.2) thì không, và ngược lại:

| | 3.8 | 4.2 |
|---|---|---|
| Dạng ghi | `curve`/`c2`/`c3`/`c4` (hoặc mảng 4 số) | mảng 4 số **mỗi kênh** |
| Không gian | **chuẩn hoá** 0..1 | **tuyệt đối** (time, value) |
| Dùng chung | một run cho mọi kênh | mỗi kênh một run |

`setCurve` của 3.8 tính với `time2 - time1 = 1` và `value2 - value1 = 1`, tức không gian đơn vị;
`setBezier` của 4.2 nhận `time1/value1/time2/value2` thật. Đã thêm biến thể `Curve::BezierUnit`
và một lượt đánh dấu theo `skeleton.spine` lúc nạp.

Kiểm chứng trên dữ liệu: khunglong có **351 curve dạng vô hướng, 0 mảng**; spineboy có
**0 vô hướng, 1136 mảng**.

### 3. Mặc định của từng thuộc tính

Format bỏ trống thuộc tính khi nó ở giá trị mặc định, và **mặc định khác nhau theo timeline**:

| Timeline | Thuộc tính | Mặc định |
|---|---|---|
| IK | mix | **1** |
| IK | softness / compress / stretch | 0 |
| Transform | rotateMix / translateMix / scaleMix / shearMix | 0 |
| Path | position / spacing / mix | 0 |
| Bone | scale x/y | **1** |
| Bone | rotate / translate / shear | 0 |

Đọc tất cả thành 0 làm constraint tự tắt: IK mix = 0 nên cả hai chân spineboy đứng im, rồi bật
lên khi gặp key có ghi `mix`.

### 4. Bộ lọc key theo thuộc tính (đã sửa ở bản trước, giữ nguyên)

`defining()` bỏ mọi key không khai báo thuộc tính đang hỏi, nên nội suy nhảy cóc qua các khung
đó. Đã bỏ: mọi key đều tham gia, key thiếu kênh đóng góp giá trị mặc định của nó.

## Kết quả

Đo bằng `find_jumps.py` (60 fps, ngưỡng 6× lân cận):

| Animation | Trước | Sau |
|---|---|---|
| spineboy walk | 28 bone nhảy, bước lớn nhất **10656** | **1** (4.4 đơn vị) |
| spineboy idle / jump | nhảy | không còn |
| spineboy run | 18 | 1 |
| khunglong walk | 87 | **0** |
| khunglong die / idle | — | **0** |

Các "spike" còn lại đã kiểm tra từng cái và đều là chủ ý: `"curve": "stepped"` trên hiệu ứng
hạt, snap có chủ đích trong `death`, và cú bắt đầu chuyển động từ trạng thái đứng yên
(`FX/Spark`). Bộ dò không phân biệt được "đứng yên rồi chuyển động" với "nhảy", nên vẫn báo.

```
116 test passed / 0 failed
```

Engine JS tham chiếu cũng đã port cùng bốn sửa đổi và sinh lại `testdata/golden.json`, nên
test đối chiếu giờ so hai bản độc lập của cùng thuật toán chuẩn — trước đây nó so hai bản
cùng sai nên luôn xanh.

Ảnh: `checks/spineboy-walk.png` (spineboy ghép đúng), `checks/walk-b/c/d.png` (rồng).

## Còn lại

Hai bone `chan_p` / `chan_t` của khunglong lệch 0.53 / 0.26 đơn vị ở setup pose (trên rig
~1000 đơn vị) — vị trí khớp tuyệt đối, chỉ góc IK lệch ~0.65°, do thứ tự áp constraint.
Ảnh hưởng thị giác không đáng kể; muốn về 0 tuyệt đối thì phải dựng lại
`update_world_transform` theo đúng `Skeleton.updateWorldTransform`.
