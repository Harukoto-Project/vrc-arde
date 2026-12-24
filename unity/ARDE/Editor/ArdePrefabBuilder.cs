using System.Collections.Generic;
using System.IO;
using nadena.dev.modular_avatar.core;
using UnityEditor;
using UnityEditor.Animations;
using UnityEngine;
using VRC.Dynamics;
using VRC.SDK3.Avatars.Components;
using VRC.SDK3.Avatars.ScriptableObjects;
using VRC.SDK3.Dynamics.Contact.Components;

namespace Arde.Editor
{
    /// <summary>
    /// 開発用。ARDE.prefab と ARDE_FX.controller をコードから作り直す。
    /// プレハブはVRCSDKとModular Avatarのコンポーネントだけでできていて、使うだけならこのコードは要らない。
    ///
    /// ギミックはコンタクトの入力と光る出力だけを持つ。ID・判定・時間はすべてアプリ側。
    /// 下のパラメータ名はアプリとの約束なので、変えると全員の再アップロードが必要になる。
    /// </summary>
    public static class ArdePrefabBuilder
    {
        public const int GimmickVersion = 1;

        // アバター → アプリ(非同期。OSCで届く)
        public const string Version = "ARDE/Version";
        public const string Touch = "ARDE/Touch"; // 他の人のARDEの手と重なっている
        public const string Near = "ARDE/Near";   // 他の人のARDEの手との近さ 0〜1
        public const string Hand = "ARDE/Hand";   // 他の人の手(ARDEなしでも)と重なっている
        public const string Self = "ARDE/Self";   // 自分の左手と重なっている
        public const string Menu = "ARDE/Menu";   // 1=交換 2=取り消し

        // アプリ → アバター(同期8bit)
        public const string Fx = "ARDE/Fx";

        private const string Tag = "ARDE";

        [MenuItem("ARDE/プレハブを再生成 (開発用)")]
        public static void Build()
        {
            var script = AssetDatabase.GUIDToAssetPath(AssetDatabase.FindAssets(nameof(ArdePrefabBuilder) + " t:MonoScript")[0]);
            var folder = Path.GetDirectoryName(Path.GetDirectoryName(script)).Replace('\\', '/');

            var root = new GameObject("ARDE");
            try
            {
                var hand = Child("Hand", root.transform);
                var contacts = Child("Contacts", hand.transform);
                var effects = ArdeExchangeFx.CreateEffects(contacts.transform);

                // 右手の中指の付け根(手のひら側)にくっつける
                var proxy = hand.AddComponent<ModularAvatarBoneProxy>();
                proxy.boneReference = HumanBodyBones.RightMiddleProximal;
                proxy.attachmentMode = BoneProxyAttachmentMode.AsChildAtRoot;

                AddContacts(contacts);
                var parameters = Parameters();
                var controller = CreateController(folder + "/ARDE_FX.controller", parameters);
                ArdeExchangeFx.AddLayers(controller, root.transform, effects);
                controller.RemoveLayer(0); // 自動で作られる空の Base Layer
                EditorUtility.SetDirty(controller);

                var merge = root.AddComponent<ModularAvatarMergeAnimator>();
                merge.animator = controller;
                merge.layerType = VRCAvatarDescriptor.AnimLayerType.FX;
                merge.pathMode = MergeAnimatorPathMode.Relative;
                merge.matchAvatarWriteDefaults = true;

                root.AddComponent<ModularAvatarParameters>().parameters = parameters;
                AddMenu(root.transform);

                PrefabUtility.SaveAsPrefabAsset(root, folder + "/ARDE.prefab");
                AssetDatabase.SaveAssets();
            }
            finally
            {
                Object.DestroyImmediate(root);
            }
        }

        private static GameObject Child(string name, Transform parent)
        {
            var child = new GameObject(name);
            child.transform.SetParent(parent, false);
            return child;
        }

        private static void AddContacts(GameObject target)
        {
            var sender = target.AddComponent<VRCContactSender>();
            sender.shapeType = ContactBase.ShapeType.Sphere;
            sender.radius = 0.04f;
            sender.collisionTags = new List<string> { Tag };

            void Receiver(string parameter, string tag, bool self, float radius = 0.05f,
                ContactReceiver.ReceiverType type = ContactReceiver.ReceiverType.Constant)
            {
                var receiver = target.AddComponent<VRCContactReceiver>();
                receiver.shapeType = ContactBase.ShapeType.Sphere;
                receiver.radius = radius;
                receiver.collisionTags = new List<string> { tag };
                receiver.localOnly = true; // パフォーマンスランクに数えられない
                receiver.allowSelf = self;
                receiver.allowOthers = !self;
                receiver.receiverType = type;
                receiver.parameter = parameter;
            }

            Receiver(Touch, Tag, false);
            Receiver(Near, Tag, false, 0.3f, ContactReceiver.ReceiverType.Proximity);
            Receiver(Hand, "Hand", false);
            Receiver(Self, "HandL", true);
        }

        private static List<ParameterConfig> Parameters()
        {
            ParameterConfig Declare(string name, ParameterSyncType type, bool synced = false) =>
                new ParameterConfig { nameOrPrefix = name, remapTo = "", syncType = type, localOnly = !synced };

            return new List<ParameterConfig>
            {
                Declare(Version, ParameterSyncType.Int),
                Declare(Touch, ParameterSyncType.Bool),
                Declare(Near, ParameterSyncType.Float),
                Declare(Hand, ParameterSyncType.Bool),
                Declare(Self, ParameterSyncType.Bool),
                Declare(Menu, ParameterSyncType.Int),
                Declare(Fx, ParameterSyncType.Int, true),
            };
        }

        private static AnimatorController CreateController(string path, List<ParameterConfig> parameters)
        {
            var controller = AnimatorController.CreateAnimatorControllerAtPath(path);
            foreach (var parameter in parameters)
                controller.AddParameter(parameter.nameOrPrefix, parameter.syncType switch
                {
                    ParameterSyncType.Int => AnimatorControllerParameterType.Int,
                    ParameterSyncType.Float => AnimatorControllerParameterType.Float,
                    _ => AnimatorControllerParameterType.Bool,
                });
            return controller;
        }

        // Expression Menu: デスクトップや、手の接触が反応しない相手との交換に使う
        private static void AddMenu(Transform root)
        {
            var submenu = MenuItem("ARDE", root, VRCExpressionsMenu.Control.ControlType.SubMenu, 1);
            submenu.gameObject.AddComponent<ModularAvatarMenuInstaller>();
            submenu.MenuSource = SubmenuSource.Children;

            var button = VRCExpressionsMenu.Control.ControlType.Button;
            MenuItem("交換", submenu.transform, button, 1);
            MenuItem("取り消し", submenu.transform, button, 2);
        }

        private static ModularAvatarMenuItem MenuItem(string name, Transform parent, VRCExpressionsMenu.Control.ControlType type, int value)
        {
            var item = Child(name, parent).AddComponent<ModularAvatarMenuItem>();
            item.Control = new VRCExpressionsMenu.Control
            {
                name = name,
                type = type,
                value = value,
                parameter = new VRCExpressionsMenu.Control.Parameter
                {
                    name = type == VRCExpressionsMenu.Control.ControlType.Button ? Menu : "",
                },
                subParameters = new VRCExpressionsMenu.Control.Parameter[0],
                labels = new VRCExpressionsMenu.Control.Label[0],
            };
            item.isSynced = false;
            item.isSaved = false;
            return item;
        }
    }
}
