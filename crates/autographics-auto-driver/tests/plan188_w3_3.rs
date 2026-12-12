use std::path::PathBuf;

use ace_av::age_package::AdvancedSimCommand;
use agp::host::surface_runtime::SurfaceRuntime;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::{Camera3d, Projection};
use agp::renderer::device::GpuDevice;
use autographics_auto_driver::lighting_env_scene::LightingEnvSession;
use glam::{Mat4, Vec3};

fn default_vp() -> Mat4 {
    Camera3d {
        eye: Vec3::new(0.0, 9.0, 16.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        projection: Projection::Perspective {
            fov_y_deg: 45.0,
            aspect: 480.0 / 320.0,
            near: 0.1,
            far: 200.0,
        },
    }
    .view_proj()
}

const SCENE_AT: &str = r#"
node AdvSimDemo {
    view-3d {
        cameraController3d cam {
            mode: "orbit"
            distance: 18.0
            pitch: -0.45
        }
        hemisphereLight sky_fill {
            sky_color: (0.7, 0.78, 0.92)
            ground_color: (0.24, 0.25, 0.3)
            energy: 1.0
        }
        directionalLight sun {
            direction: (0.4, 0.85, 0.35)
            color: (1.0, 0.96, 0.9)
            energy: 1.4
        }
        navMesh3d maze_grid {
            width: 18.0
            depth: 18.0
            cell_size: 0.5
            agent_radius: 0.35
            preset: "maze"
        }
        navAgent3d runner {
            navmesh: "maze_grid"
            start: [-6.0, 0.0, -6.0]
            goal: [6.0, 0.0, 6.0]
            speed: 4.5
        }
        ikChain3d arm {
            solver: "ccd"
            root: [-2.0, 0.2, 0.0]
            target: [-0.5, 1.5, 0.8]
            lengths: [1.1, 0.9, 0.8, 0.6]
            follow_agent: "runner"
        }
        keyframeRig3d carousel {
            preset: "diorama"
            position: [3.5, 0.0, -3.5]
            scale: 0.6
            morph_weight: 0.25
        }
        transmissionMaterial3d crystal {
            kind: "sphere"
            position: [0.0, 1.6, 2.5]
            scale: 1.2
            ior: 1.52
            transmission: 0.92
            thickness: 1.2
            dispersion: 0.5
        }
        postfxAdvanced3d fx {
            ssao_enabled: true
            ssao_radius: 0.8
            ssao_intensity: 1.3
            dof_enabled: false
            dof_focus_distance: 14.0
            dof_focus_range: 4.0
            dof_bokeh_radius: 2.5
        }
    }
}
"#;

#[test]
fn plan188_resident_navmesh_ik_transmission_and_postfx_session() {
    let gpu = GpuDevice::new().expect("gpu");
    let mut runtime = SurfaceRuntime::new(gpu).expect("runtime");
    let modules = vec![("main".to_string(), SCENE_AT.to_string())];
    let mut session = LightingEnvSession::mount_advanced_sim(
        &mut runtime,
        &modules,
        "main",
        PathBuf::from("."),
        [480.0, 320.0],
        Vec3::new(0.0, 9.0, 16.0),
        default_vp(),
    )
    .expect("mount advanced_sim");

    assert!(session.has_advanced_sim());
    let w0 = session.advanced_sim_witness().expect("w0");
    assert_eq!(w0.profile, "age3d.advanced-sim-render.v1");
    assert!(w0.nav_agents["runner"].path_waypoints >= 2);
    assert!(w0.ik_chains["arm"].joint_count == 5);
    assert!(w0.postfx_advanced.as_ref().unwrap().ssao_enabled);
    let img0 = runtime.capture(session.surface(), "w33-0").unwrap().1;

    session
        .step_camera(&mut runtime, 1.2, CameraControlInput::default())
        .expect("step");
    let w1 = session.advanced_sim_witness().expect("w1");
    assert_ne!(w0.nav_agents["runner"].agent_pos, w1.nav_agents["runner"].agent_pos);
    runtime.frame(None, &Default::default()).unwrap();
    let img1 = runtime.capture(session.surface(), "w33-1").unwrap().1;
    assert_ne!(img0, img1);

    session
        .advanced_sim_command(
            &mut runtime,
            &AdvancedSimCommand::SetPostFxAdvanced {
                id: "fx".into(),
                ssao_enabled: false,
                ssao_intensity: 0.0,
                dof_enabled: true,
                dof_focus_distance: 8.0,
                dof_focus_range: 2.0,
                dof_bokeh_radius: 4.0,
            },
        )
        .expect("toggle fx");
    let w2 = session.advanced_sim_witness().expect("w2");
    assert!(!w2.postfx_advanced.as_ref().unwrap().ssao_enabled);
    assert!(w2.postfx_advanced.as_ref().unwrap().dof_enabled);
}
