using System.Collections.Generic;
using UnityEditor;
using UnityEditor.Animations;
using UnityEngine;
using VRC.SDK3.Avatars.Components;
using VRC.SDKBase;

namespace Arde.Editor
{
    /// <summary>
    /// エフェクトとアニメーター。いつ何を出すかはアプリが ARDE/Fx で指示する。
    /// </summary>
    internal static class ArdeExchangeFx
    {
        // ARDE/Fx の値 = 配列の位置 + 1 (0は消灯)。app/lib/exchange.mjs と合わせる
        private static readonly string[] Names = { "Charging", "Success", "Error", "Waiting" };

        /// <summary>エフェクトのオブジェクトを作る。順番は Names と同じ。</summary>
        public static GameObject[] CreateEffects(Transform parent)
        {
            // 外側から手に集まる
            var charging = CreateParticles("Charging", parent, new Color(0.35f, 0.8f, 1f), 0.09f, -0.16f, 0.5f, 0.012f);
            Loop(charging, 70f);
            // 手の上で弾けて広がる
            var success = CreateParticles("Success", parent, Color.white, 0.02f, 0.45f, 0.8f, 0.02f);
            Burst(success, 60);
            var error = CreateParticles("Error", parent, new Color(1f, 0.3f, 0.3f), 0.02f, 0.15f, 0.6f, 0.018f);
            Burst(error, 30);
            // 相手を待っている間、手元に漂う
            var waiting = CreateParticles("Waiting", parent, new Color(1f, 0.82f, 0.3f), 0.035f, 0f, 0.6f, 0.01f);
            Loop(waiting, 30f);

            return new[] { charging, success, error, waiting };
        }

        private static GameObject CreateParticles(string name, Transform parent, Color color,
            float radius, float speed, float lifetime, float size)
        {
            var target = new GameObject(name);
            target.transform.SetParent(parent, false);
            var particles = target.AddComponent<ParticleSystem>();

            var main = particles.main;
            main.scalingMode = ParticleSystemScalingMode.Hierarchy;
            main.maxParticles = 100;
            main.startColor = color;
            main.startSpeed = speed;
            main.startLifetime = lifetime;
            main.startSize = size;

            var shape = particles.shape;
            shape.shapeType = ParticleSystemShapeType.Sphere;
            shape.radius = radius;

            target.GetComponent<ParticleSystemRenderer>().sharedMaterial =
                AssetDatabase.GetBuiltinExtraResource<Material>("Default-Particle.mat");
            target.SetActive(false);
            return target;
        }

        private static void Loop(GameObject target, float rate)
        {
            var emission = target.GetComponent<ParticleSystem>().emission;
            emission.rateOverTime = rate;
        }

        private static void Burst(GameObject target, int count)
        {
            var particles = target.GetComponent<ParticleSystem>();
            var main = particles.main;
            main.loop = false;
            main.duration = 1f;
            var emission = particles.emission;
            emission.rateOverTime = 0f;
            emission.SetBursts(new[] { new ParticleSystem.Burst(0f, count) });
        }

        /// <param name="root">アニメーションのパスの起点(プレハブのルート)</param>
        public static void AddLayers(AnimatorController controller, Transform root, GameObject[] effects)
        {
            AddVersionLayer(controller);
            AddEffectLayer(controller, root, effects);
        }

        // アプリがギミックの版を知るためのもの。読み込み時に0から1に変わり、OSCで届く
        private static void AddVersionLayer(AnimatorController controller)
        {
            var machine = AddLayer(controller, "ARDE Version");
            var state = AddState(machine, controller, "Version", new AnimationClip { name = "ARDE_Empty" });
            var driver = state.AddStateMachineBehaviour<VRCAvatarParameterDriver>();
            driver.localOnly = true;
            driver.parameters = new List<VRC_AvatarParameterDriver.Parameter>
            {
                new VRC_AvatarParameterDriver.Parameter
                {
                    type = VRC_AvatarParameterDriver.ChangeType.Set,
                    name = ArdePrefabBuilder.Version,
                    value = ArdePrefabBuilder.GimmickVersion,
                },
            };
        }

        // ARDE/Fx は同期されるので、他の人の画面でも同じように光る
        private static void AddEffectLayer(AnimatorController controller, Transform root, GameObject[] effects)
        {
            var machine = AddLayer(controller, "ARDE Effect");
            var paths = System.Array.ConvertAll(effects, e => AnimationUtility.CalculateTransformPath(e.transform, root));

            for (var value = 0; value <= Names.Length; value++)
            {
                var name = value == 0 ? "Off" : Names[value - 1];
                var state = AddState(machine, controller, name, EffectClip(name, paths, value - 1));
                if (value == 0) machine.defaultState = state;
                Enter(machine, state).AddCondition(AnimatorConditionMode.Equals, value, ArdePrefabBuilder.Fx);
                // 知らない値は消灯扱い
                if (value == 0) Enter(machine, state).AddCondition(AnimatorConditionMode.Greater, Names.Length, ArdePrefabBuilder.Fx);
            }
        }

        private static AnimatorStateTransition Enter(AnimatorStateMachine machine, AnimatorState state)
        {
            var transition = machine.AddAnyStateTransition(state);
            transition.hasExitTime = false;
            transition.duration = 0f;
            transition.canTransitionToSelf = false;
            return transition;
        }

        private static AnimatorStateMachine AddLayer(AnimatorController controller, string name)
        {
            controller.AddLayer(name);
            var layers = controller.layers;
            layers[layers.Length - 1].defaultWeight = 1f;
            controller.layers = layers;
            return layers[layers.Length - 1].stateMachine;
        }

        private static AnimatorState AddState(AnimatorStateMachine machine, AnimatorController controller,
            string name, AnimationClip clip)
        {
            AssetDatabase.AddObjectToAsset(clip, controller);
            var state = machine.AddState(name);
            state.motion = clip;
            state.writeDefaultValues = true; // Modular Avatar がアバターに合わせる
            return state;
        }

        // 全エフェクトのON/OFFを明示するので、Write Defaults のどちらでも動く
        private static AnimationClip EffectClip(string name, string[] paths, int active)
        {
            var clip = new AnimationClip { name = "ARDE_Effect_" + name };
            var seconds = 2f;
            for (var i = 0; i < paths.Length; i++)
                clip.SetCurve(paths[i], typeof(GameObject), "m_IsActive", AnimationCurve.Constant(0f, seconds, i == active ? 1f : 0f));

            // 重ねている間は2秒かけて縮み、進み具合が分かるようにする
            var charging = active == 0;
            var scale = AnimationCurve.Linear(0f, charging ? 1.6f : 1f, seconds, charging ? 0.45f : 1f);
            foreach (var axis in new[] { "x", "y", "z" })
                clip.SetCurve(paths[0], typeof(Transform), "localScale." + axis, scale);
            return clip;
        }
    }
}
