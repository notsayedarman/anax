import { Canvas } from "@react-three/fiber";

/// Shell: the character canvas fills the transparent window; UI panels layer
/// over it later (chat, settings).
export default function App() {
  return (
    <div className="overlay">
      <Canvas
        className="scene"
        camera={{ position: [0, 1.2, 4], fov: 35 }}
        gl={{ alpha: true, antialias: true }}
      >
        <ambientLight intensity={0.8} />
        <directionalLight position={[3, 5, 2]} intensity={1.2} />
        <mesh position={[0, 0.8, 0]}>
          <sphereGeometry args={[0.35, 32, 32]} />
          <meshStandardMaterial color="#8fd8ff" emissive="#2f6bff" emissiveIntensity={0.4} />
        </mesh>
      </Canvas>
    </div>
  );
}
