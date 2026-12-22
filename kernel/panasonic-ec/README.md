# panasonic-ec (M1 offline build)

M1 只读内核模块的离线编译目录。**本目录不自动加载模块、不安装、不调用任何
ACPI/EC 方法**；真机加载需后续单独授权与验收。

## 离线编译

```sh
make -C /lib/modules/$(uname -r)/build M="$PWD/kernel/panasonic-ec" modules
```

或在本目录：

```sh
make KDIR=/lib/modules/$(uname -r)/build
```

默认 `KDIR ?= /lib/modules/$(shell uname -r)/build`；目标 `modules` 只生成
`panasonic-ec.ko` 等构建产物，不执行 `modules_install` 或加载动作。构建产物由
本地 `.gitignore` 忽略。

## 加载前说明（本轮不执行）

- 模块初始化只做 DMI `CFSV1*` 检查、ACPI 命名空间路径查找与只读 hwmon/vendor
  属性注册；init/exit 不调用 ACPI 评估方法，只有属性 read 回调才读取。
- M1 不存在任何写 EC 路径、写属性或模块参数。
- 真机测试前由 lead/用户单独授权；加载/卸载、零写审计与温度对照属于后续验收。
- 分发时需按发行版流程处理 DKMS 与 MOK 签名（本文件仅为文字说明，不执行）。
